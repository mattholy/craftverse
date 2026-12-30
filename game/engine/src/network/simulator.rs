use super::*;
use std::collections::VecDeque;

/// Deterministic one-way link. Loss drops datagrams, reliable retries add delay.
/// Extra copies model application retries, including duplicates on reconnect.
#[derive(Default, Copy, Clone)]
pub struct Delivery {
    pub delay: u64,
    pub loss: bool,
    pub duplicate: bool,
}
struct Packet {
    at: u64,
    bytes: Vec<u8>,
}
pub struct Link {
    datagram: usize,
    parallel: usize,
    capacity: usize,
    control: VecDeque<Packet>,
    chunks: VecDeque<Packet>,
    live: VecDeque<Packet>,
}
impl Link {
    pub fn new(datagram: usize, parallel: usize, capacity: usize) -> Result<Self, Fault> {
        if parallel == 0 || capacity < parallel {
            return Err(Fault::Limit);
        }
        Ok(Self {
            datagram,
            parallel,
            capacity,
            control: VecDeque::new(),
            chunks: VecDeque::new(),
            live: VecDeque::new(),
        })
    }
    pub fn clear(&mut self) {
        self.control.clear();
        self.chunks.clear();
        self.live.clear();
    }
    pub fn set_datagram_limit(&mut self, size: usize) {
        self.datagram = size;
        self.live.retain(|packet| packet.bytes.len() <= size);
    }
    pub fn send(&mut self, now: u64, f: Frame, d: Delivery) -> Result<(), Fault> {
        let lane = f.message.lane();
        let bytes = f.encode();
        let mut at = now.saturating_add(d.delay);
        let queue = match lane {
            Lane::Control => &mut self.control,
            Lane::Chunk => &mut self.chunks,
            Lane::Realtime => {
                if bytes.len() > self.datagram {
                    return Err(Fault::Limit);
                }
                if d.loss {
                    return Ok(());
                }
                &mut self.live
            }
        };
        if d.loss {
            at = at.saturating_add(1)
        }
        let count = 1 + usize::from(d.duplicate);
        if lane != Lane::Realtime && queue.len().saturating_add(count) > self.capacity {
            return Err(Fault::Limit);
        }
        for _ in 0..count {
            if queue.len() == self.capacity {
                queue.pop_front();
            }
            queue.push_back(Packet {
                at,
                bytes: bytes.clone(),
            });
        }
        Ok(())
    }
    pub fn poll(&mut self, now: u64) -> Option<Result<Frame, Fault>> {
        for (lane, q, limit) in [
            (Lane::Control, &mut self.control, 1),
            (Lane::Realtime, &mut self.live, self.capacity),
            (Lane::Chunk, &mut self.chunks, self.parallel),
        ] {
            if let Some(index) = q.iter().take(limit).position(|p| p.at <= now) {
                return Some(Frame::decode(lane, &q.remove(index)?.bytes));
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn frame(m: Message) -> Frame {
        Frame::new(1, Scope::default(), m)
    }
    #[test]
    fn congestion_and_size() {
        let mut l = Link::new(1024, 1, 2).unwrap();
        let full = frame(Message::Full {
            chunk: 1,
            revision: 2,
            value: 7,
        });
        let urgent = frame(Message::Resync { chunk: 1 });
        let delayed = Delivery {
            delay: 5,
            ..Delivery::default()
        };
        l.send(0, full, delayed).unwrap();
        l.send(0, full, Delivery::default()).unwrap();
        assert_eq!(l.send(0, full, delayed), Err(Fault::Limit));
        l.send(0, urgent, Delivery::default()).unwrap();
        assert_eq!(l.poll(0), Some(Ok(urgent)));
        assert_eq!(l.poll(0), None);
        let pos = |sequence| {
            frame(Message::Snapshot {
                entity: 4,
                sequence,
                tick: 1,
                processed: 0,
                position: [0, 0],
            })
        };
        for i in 1..=3 {
            l.send(0, pos(i), Delivery::default()).unwrap()
        }
        assert_eq!(l.poll(1), Some(Ok(pos(2))));
        l.set_datagram_limit(pos(3).encode().len() - 1);
        assert_eq!(l.send(0, pos(3), delayed), Err(Fault::Limit));
        assert_eq!(l.poll(1), None);
        assert_eq!(l.poll(5), Some(Ok(full)));
        assert_eq!(Frame::length([255; 4]), Err(Fault::Limit));
        assert_eq!(
            Frame::decode(Lane::Control, &[0, 0, 0, 1, 255]),
            Err(Fault::Invalid)
        );
    }
    #[test]
    fn repair_after_cross_lane_reorder_and_outage() {
        let mut a = Replica::default();
        let mut b = Replica::default();
        let mut link = Link::new(1200, 2, 4).unwrap();
        let full = frame(Message::Full {
            chunk: 0,
            revision: 1,
            value: 2,
        });
        let delta = frame(Message::Delta {
            chunk: 0,
            base: 1,
            revision: 2,
            value: 1,
        });
        for r in [&mut a, &mut b] {
            r.bind(1, full.scope)
        }
        a.receive(full).unwrap();
        a.receive(delta).unwrap();
        link.send(
            0,
            full,
            Delivery {
                delay: 5,
                loss: true,
                duplicate: false,
            },
        )
        .unwrap();
        link.send(
            0,
            delta,
            Delivery {
                duplicate: true,
                ..Delivery::default()
            },
        )
        .unwrap();
        for _ in 0..2 {
            assert!(b.receive(link.poll(1).unwrap().unwrap()).unwrap().is_some());
        }
        link.clear();
        b.bind(2, full.scope);
        let current = Frame::new(
            2,
            full.scope,
            Message::Full {
                chunk: 0,
                revision: 2,
                value: 1,
            },
        );
        link.send(
            10,
            current,
            Delivery {
                delay: 2,
                ..Delivery::default()
            },
        )
        .unwrap();
        assert!(link.poll(11).is_none());
        b.receive(link.poll(12).unwrap().unwrap()).unwrap();
        assert_eq!(a.chunk(0), b.chunk(0));
    }
}
