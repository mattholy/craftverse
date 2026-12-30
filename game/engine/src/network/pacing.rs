use super::*;
use std::collections::VecDeque;

struct Entry {
    frame: Frame,
    bytes: usize,
}
/// Per-peer outbound budget. Control, fresh motion, nearby chunks and distant
/// summaries each have reserved queue space. Recreate on session/scope change.
pub struct Outbox {
    binding: (u64, Scope),
    queues: [VecDeque<Entry>; 4],
    capacity: usize,
    ceiling: usize,
    rate: usize,
    credit: usize,
}
impl Outbox {
    pub fn new(
        session: u64,
        scope: Scope,
        bytes_per_tick: usize,
        capacity: usize,
    ) -> Result<Self, Fault> {
        if bytes_per_tick == 0 || capacity == 0 {
            return Err(Fault::Limit);
        }
        Ok(Self {
            binding: (session, scope),
            queues: Default::default(),
            capacity,
            ceiling: bytes_per_tick,
            rate: bytes_per_tick,
            credit: 0,
        })
    }
    pub fn rate(&self) -> usize {
        self.rate
    }
    /// Feed back transport pressure once per host tick. Cap unused credit at one frame
    /// or two ticks' allowance, whichever is larger.
    pub fn refill(&mut self, congested: bool) {
        if congested {
            self.rate = (self.rate / 2).max(self.ceiling.div_ceil(8));
            self.credit = self.credit.min(MAX_FRAME + 4);
        } else {
            self.rate = self
                .rate
                .saturating_add(self.ceiling.div_ceil(8))
                .min(self.ceiling);
        }
        self.credit = self
            .credit
            .saturating_add(self.rate)
            .min(self.ceiling.saturating_mul(2).max(MAX_FRAME + 4));
    }
    /// Backpressure is explicit for reliable data. On Limit the producer must
    /// retry or regenerate from the latest authoritative baseline.
    pub fn queue(&mut self, frame: Frame, distant: bool) -> Result<(), Fault> {
        if self.binding != (frame.session, frame.scope) {
            return Err(Fault::Stale);
        }
        let index = match frame.message.lane() {
            Lane::Control => 0,
            Lane::Realtime => 1,
            Lane::Chunk if distant => 3,
            Lane::Chunk => 2,
        };
        let q = &mut self.queues[index];
        if let Message::Snapshot {
            entity, sequence, ..
        } = frame.message
            && let Some(i) = q.iter().position(
                |e| matches!(e.frame.message,Message::Snapshot{entity:id,..} if id==entity),
            )
        {
            if matches!(q[i].frame.message,Message::Snapshot{sequence:old,..} if old>=sequence) {
                return Err(Fault::Stale);
            }
            q.remove(i);
        }
        if q.len() >= self.capacity {
            if index != 1 {
                return Err(Fault::Limit);
            }
            q.pop_front();
        }
        q.push_back(Entry {
            frame,
            bytes: frame.encode().len(),
        });
        Ok(())
    }
    pub fn pop(&mut self) -> Option<Frame> {
        let allowed = if self.rate < self.ceiling { 3 } else { 4 };
        let q = self.queues[..allowed].iter_mut().find(|q| !q.is_empty())?;
        let bytes = q.front()?.bytes;
        self.credit = self.credit.checked_sub(bytes)?;
        Some(q.pop_front()?.frame)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_peers_and_delayed_terrain() {
        let frame = |m| Frame::new(1, Scope::default(), m);
        let chunk = |chunk| {
            frame(Message::Full {
                chunk,
                revision: 3,
                value: 9,
            })
        };
        let snap = |sequence| {
            frame(Message::Snapshot {
                entity: 0,
                tick: sequence,
                sequence,
                processed: 0,
                position: [4, 5],
            })
        };
        let ack = frame(Message::Ack {
            id: 42,
            inventory: 2,
        });
        let mut slow = Outbox::new(1, Scope::default(), 2048, 1).unwrap();
        let mut fast = Outbox::new(1, Scope::default(), 2048, 1).unwrap();
        for q in [&mut slow, &mut fast] {
            q.queue(chunk(99), true).unwrap();
            assert_eq!(q.queue(chunk(100), true), Err(Fault::Limit));
            q.queue(chunk(1), false).unwrap();
            q.queue(snap(3), false).unwrap();
            q.queue(snap(5), false).unwrap();
            assert_eq!(q.queue(snap(4), false), Err(Fault::Stale));
            q.queue(ack, false).unwrap();
            assert_eq!(q.pop(), None);
        }
        slow.refill(true);
        fast.refill(false);
        for q in [&mut slow, &mut fast] {
            assert_eq!(q.pop(), Some(ack));
            assert_eq!(q.pop(), Some(snap(5)));
            assert_eq!(q.pop(), Some(chunk(1)));
        }
        assert_eq!(fast.pop(), Some(chunk(99)));
        assert_eq!(slow.pop(), None);
        for _ in 0..20 {
            slow.refill(true)
        }
        assert_eq!(slow.rate(), 256);
        for _ in 0..7 {
            slow.refill(false)
        }
        assert_eq!(slow.pop(), Some(chunk(99)));
    }
    #[test]
    fn narrow_link_accumulates_one_frame() {
        let mut q = Outbox::new(1, Scope::default(), 10, 1).unwrap();
        let f = Frame::new(1, Scope::default(), Message::Resync { chunk: 1 });
        q.queue(f, false).unwrap();
        for _ in 0..100 {
            q.refill(true)
        }
        assert_eq!(q.pop(), Some(f));
        let mut q = Outbox::new(1, Scope::default(), 10, 1).unwrap();
        q.queue(f, false).unwrap();
        let ticks = f.encode().len().div_ceil(10);
        for _ in 1..ticks {
            q.refill(false);
            assert_eq!(q.pop(), None)
        }
        q.refill(false);
        assert_eq!(q.pop(), Some(f));
    }
}

#[cfg(test)]
mod weak_network {
    use super::*;
    use std::num::NonZeroU32;
    #[test]
    fn recover_under_delay_jitter_loss_and_shared_terrain_load() {
        for (rtt, loss_percent, bytes) in [
            (20, 0, 6250),
            (100, 1, 1600),
            (300, 10, 1600),
            (300, 20, 1600),
        ] {
            let scope = Scope::default();
            let mut box_out = Outbox::new(8, scope, bytes, 16).unwrap();
            let mut wire = Link::new(1200, 2, 64).unwrap();
            let mut replica = Replica::default();
            replica.bind(8, scope);
            let mut view = RemoteView::new(8, scope, 9, NonZeroU32::new(50).unwrap());
            let frame = |message| Frame::new(8, scope, message);
            let mut acks = 0;
            let mut delivered = 0;
            for tick in 0..240 {
                let now = tick * 50;
                if tick < 200 {
                    if tick % 20 == 0 {
                        box_out
                            .queue(
                                frame(Message::Ack {
                                    id: tick,
                                    inventory: 2,
                                }),
                                false,
                            )
                            .unwrap();
                    }
                    if tick % 10 == 0 {
                        box_out
                            .queue(
                                frame(Message::Full {
                                    chunk: 1,
                                    revision: tick,
                                    value: 7,
                                }),
                                false,
                            )
                            .unwrap();
                    }
                    box_out
                        .queue(
                            frame(Message::Snapshot {
                                entity: 9,
                                sequence: tick,
                                tick,
                                processed: 0,
                                position: [tick as i64, 0],
                            }),
                            false,
                        )
                        .unwrap();
                }
                if tick == 60 {
                    for chunk in 10..26 {
                        box_out
                            .queue(
                                frame(Message::Full {
                                    chunk,
                                    revision: 1,
                                    value: 9,
                                }),
                                true,
                            )
                            .unwrap();
                    }
                }
                box_out.refill((60..100).contains(&tick));
                while let Some(f) = box_out.pop() {
                    let jitter = if rtt == 20 {
                        0
                    } else {
                        (tick * 73 % 101) as i64 - 50
                    };
                    let delay = (rtt / 2 + jitter).max(0) as u64;
                    wire.send(
                        now,
                        f,
                        Delivery {
                            delay,
                            loss: tick * 37 % 100 < loss_percent,
                            duplicate: tick % 17 == 0 && f.message.lane() == Lane::Realtime,
                        },
                    )
                    .unwrap();
                }
                while let Some(incoming) = wire.poll(now) {
                    let f = incoming.unwrap();
                    if matches!(f.message, Message::Ack { .. }) {
                        acks += 1;
                        continue;
                    }
                    if matches!(f.message, Message::Snapshot { .. }) && view.push(f, now).is_ok() {
                        delivered += 1;
                    }
                    replica.receive(f).unwrap();
                }
                if let Some(render) = view.render(now) {
                    assert!(render[0].is_finite());
                }
            }
            assert_eq!(acks, 10);
            assert!(delivered > 100);
            assert_eq!(replica.entity(9), Some((199, [199, 0])));
            assert_eq!(replica.chunk(1), Some((190, 7)));
            for chunk in 10..26 {
                assert_eq!(replica.chunk(chunk), Some((1, 9)))
            }
        }
    }
}
