use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Replica {
    binding: Option<(u64, Scope)>,
    chunks: BTreeMap<u64, (u64, u32)>,
    entities: BTreeMap<u64, (u64, [i64; 2])>,
}
impl Replica {
    /// Only called after a reliable admission or transition confirmation.
    pub fn bind(&mut self, session: u64, scope: Scope) {
        *self = Self {
            binding: Some((session, scope)),
            ..Self::default()
        };
    }
    pub fn chunk(&self, id: u64) -> Option<(u64, u32)> {
        self.chunks.get(&id).copied()
    }
    pub fn entity(&self, id: u64) -> Option<(u64, [i64; 2])> {
        self.entities.get(&id).copied()
    }
    pub fn receive(&mut self, f: Frame) -> Result<Option<Frame>, Fault> {
        if self.binding != Some((f.session, f.scope)) {
            return Err(Fault::Stale);
        }
        match f.message {
            Message::Snapshot {
                entity,
                sequence,
                position,
                ..
            } => {
                if self.entity(entity).is_none_or(|(last, _)| last < sequence) {
                    self.entities.insert(entity, (sequence, position));
                }
            }
            Message::Full {
                chunk,
                revision,
                value,
            } => {
                if self.chunk(chunk).is_none_or(|(last, _)| last < revision) {
                    self.chunks.insert(chunk, (revision, value));
                }
            }
            Message::Delta {
                chunk,
                base,
                revision,
                value,
            } => {
                if base >= revision {
                    return Err(Fault::Invalid);
                }
                let current = self.chunk(chunk).map(|(rev, _)| rev);
                if current.is_some_and(|rev| rev >= revision) {
                    return Ok(None);
                }
                if current != Some(base) {
                    return Ok(Some(Frame::new(
                        f.session,
                        f.scope,
                        Message::Resync { chunk },
                    )));
                }
                self.chunks.insert(chunk, (revision, value));
            }
            _ => return Err(Fault::Invalid),
        }
        Ok(None)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gap_repair_and_reconnect() {
        let mut client = Replica::default();
        let f = |m| Frame::new(1, Scope::default(), m);
        client.bind(1, Scope::default());
        let delta = f(Message::Delta {
            chunk: 0,
            base: 3,
            revision: 4,
            value: 2,
        });
        let request = f(Message::Resync { chunk: 0 });
        assert_eq!(client.receive(delta), Ok(Some(request)));
        let full = f(Message::Full {
            chunk: 0,
            revision: 3,
            value: 1,
        });
        for packet in [full, delta, delta, full] {
            assert_eq!(client.receive(packet), Ok(None))
        }
        assert_eq!(client.chunk(0), Some((4, 2)));
        for (entity, sequence) in [(1, 1), (1, 5), (2, 2), (1, 3)] {
            client
                .receive(f(Message::Snapshot {
                    entity,
                    sequence,
                    position: [sequence as i64, 0],
                    tick: sequence,
                    processed: 0,
                }))
                .unwrap();
        }
        assert_eq!(client.entity(1), Some((5, [5, 0])));
        assert_eq!(client.entity(2), Some((2, [2, 0])));
        client.bind(2, Scope::default());
        assert_eq!(client.receive(full), Err(Fault::Stale));
        assert_eq!(client.chunk(0), None);
        assert_eq!(
            client
                .receive(Frame::new(2, delta.scope, delta.message))
                .unwrap()
                .unwrap()
                .message,
            request.message
        );
    }
}
