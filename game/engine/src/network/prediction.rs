use super::*;
use crate::{Input, Player};
use std::collections::VecDeque;

pub(super) fn step(position: [i64; 2], movement: [i16; 2]) -> [i64; 2] {
    let mut player = Player {
        position,
        ..Player::default()
    };
    player.apply_inputs([Input {
        movement,
        ..Input::default()
    }]);
    player.position
}
/// One predicted avatar. Coordinates here are simulation units, not pixels.
/// Rebinding on a reliable teleport/rejoin discards the previous history.
#[derive(Default)]
pub struct Prediction {
    binding: Option<(u64, Scope, u64)>,
    position: [i64; 2],
    sent: u64,
    processed: u64,
    latest: Option<(u64, u64)>,
    pending: VecDeque<(u64, u64, [i16; 2])>,
}
impl Prediction {
    pub fn bind(&mut self, session: u64, scope: Scope, entity: u64, position: [i64; 2]) {
        *self = Self {
            binding: Some((session, scope, entity)),
            position,
            ..Self::default()
        }
    }
    pub fn start(&mut self, ready: Frame, entity: u64) -> Result<(), Fault> {
        let Message::Ready { position, tick, .. } = ready.message else {
            return Err(Fault::Invalid);
        };
        self.bind(ready.session, ready.scope, entity, position);
        self.latest = Some((tick, tick));
        Ok(())
    }
    pub fn disconnect(&mut self) {
        *self = Self::default()
    }
    pub fn position(&self) -> [i64; 2] {
        self.position
    }
    pub fn predict(&mut self, movement: [i16; 2]) -> Result<Frame, Fault> {
        let (session, scope, _) = self.binding.ok_or(Fault::Session)?;
        if self.pending.len() >= 64 {
            return Err(Fault::Limit);
        }
        self.sent = self.sent.checked_add(1).ok_or(Fault::Limit)?;
        let seen_tick = self.latest.map_or(0, |(_, t)| t);
        self.pending.push_back((self.sent, seen_tick, movement));
        self.position = step(self.position, movement);
        Ok(Frame::new(
            session,
            scope,
            Message::Input {
                seen_tick,
                sequence: self.sent,
                movement,
            },
        ))
    }
    /// Return the pre-correction position so rendering may smooth small corrections.
    pub fn reconcile(&mut self, f: Frame) -> Result<[i64; 2], Fault> {
        let Message::Snapshot {
            entity,
            sequence,
            tick,
            processed,
            position,
        } = f.message
        else {
            return Err(Fault::Invalid);
        };
        if self.binding != Some((f.session, f.scope, entity))
            || self
                .latest
                .is_some_and(|(seq, t)| sequence <= seq || tick < t)
            || processed < self.processed
            || processed > self.sent
        {
            return Err(Fault::Stale);
        }
        self.latest = Some((sequence, tick));
        self.processed = processed;
        while self.pending.front().is_some_and(|(seq, seen, _)| {
            *seq <= processed || tick.saturating_sub(*seen) > super::MAX_INPUT_AGE
        }) {
            self.pending.pop_front();
        }
        let before = self.position;
        self.position = self
            .pending
            .iter()
            .fold(position, |p, (_, _, m)| step(p, *m));
        Ok(before)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collision_correction_replays_only_pending_inputs() {
        let mut p = Prediction::default();
        p.bind(7, Scope::default(), 2, [0; 2]);
        for _ in 0..3 {
            p.predict([1, 0]).unwrap();
        }
        let ack = Frame::new(
            7,
            Scope::default(),
            Message::Snapshot {
                entity: 2,
                sequence: 8,
                tick: 10,
                processed: 2,
                position: [1, 0],
            },
        );
        assert_eq!(p.reconcile(ack), Ok([3, 0]));
        assert_eq!(p.position(), [2, 0]);
        assert_eq!(p.reconcile(ack), Err(Fault::Stale));
        for _ in 0..63 {
            p.predict([0, 1]).unwrap();
        }
        assert_eq!(p.predict([1, 0]), Err(Fault::Limit));
        p.bind(
            7,
            Scope {
                dimension: 2,
                generation: 1,
            },
            2,
            [8, 8],
        );
        assert_eq!(p.reconcile(ack), Err(Fault::Stale));
        p.predict([0, 1]).unwrap();
        assert_eq!(p.position(), [8, 9]);
        p.disconnect();
        assert_eq!(p.predict([0, 0]), Err(Fault::Session));
    }
}
