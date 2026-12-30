use super::*;

#[derive(Default)]
pub(super) struct Budget {
    pub commands: u8,
    inputs: u8,
}
#[derive(Default)]
pub(super) struct Motion {
    processed: u64,
    pending: Option<(u64, [i16; 2])>,
    pub position: [i64; 2],
}

impl Motion {
    pub(super) fn at(position: [i64; 2]) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }
}
impl Authority {
    /// Coalesce held controls. Only advance_tick may move a player.
    pub fn input(&mut self, s: Session, f: Frame) -> Result<(), Fault> {
        if self.scope(s)? != f.scope || f.session != s.number {
            return Err(Fault::Session);
        }
        let role = self.roles.get_mut(&s.key).unwrap();
        let left = &mut role.budget.inputs;
        if *left >= 8 {
            return Err(Fault::Limit);
        }
        *left += 1;
        let Message::Input {
            sequence,
            movement,
            seen_tick,
        } = f.message
        else {
            return Err(Fault::Invalid);
        };
        let m = &mut role.motion;
        if seen_tick > self.tick
            || self.tick - seen_tick > MAX_INPUT_AGE
            || sequence <= m.pending.map_or(m.processed, |v| v.0)
        {
            return Err(Fault::Stale);
        }
        if movement
            .into_iter()
            .map(|x| i64::from(x).pow(2))
            .sum::<i64>()
            > 100 * 100
        {
            return Err(Fault::Denied);
        }
        m.pending = Some((sequence, movement));
        Ok(())
    }
    pub fn advance_tick(&mut self) -> Result<(), Fault> {
        self.tick = self.tick.checked_add(1).ok_or(Fault::Limit)?;
        for r in self.roles.values_mut() {
            r.budget = Budget::default();
            if let Some((sequence, movement)) = r.motion.pending.take()
                && r.active != 0
            {
                r.motion.position = prediction::step(r.motion.position, movement);
                r.motion.processed = sequence;
            }
        }
        Ok(())
    }
    pub fn snapshot(&self, s: Session, entity: u64) -> Result<Frame, Fault> {
        let r = self.role(s)?;
        Ok(Frame::new(
            s.number,
            r.scope,
            Message::Snapshot {
                entity,
                sequence: self.tick,
                tick: self.tick,
                processed: r.motion.processed,
                position: r.motion.position,
            },
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flood_cannot_buy_ticks_or_reset_a_budget() {
        let mut h = Authority::new(4, 100, [0; 32], [2; 32], [3; 32]);
        let s = h.admit(identity::fixture(9)).unwrap();
        let input = |s: Session, sequence, movement| {
            Frame::new(
                s.number,
                Scope::default(),
                Message::Input {
                    sequence,
                    movement,
                    seen_tick: 0,
                },
            )
        };
        let take = |s: Session, id| {
            Frame::new(
                s.number,
                Scope::default(),
                Message::Command {
                    id,
                    action: Action::Take(1),
                },
            )
        };
        assert_eq!(h.input(s, input(s, 1, [i16::MIN; 2])), Err(Fault::Denied));
        assert_eq!(h.input(s, input(s, 1, [100, 100])), Err(Fault::Denied));
        for n in 1..=6 {
            h.input(s, input(s, n, [100, 0])).unwrap()
        }
        for n in 7..1000 {
            assert_eq!(h.input(s, input(s, n, [100, 0])), Err(Fault::Limit))
        }
        h.advance_tick().unwrap();
        assert!(matches!(
            h.snapshot(s, 1).unwrap().message,
            Message::Snapshot {
                position: [100, 0],
                processed: 6,
                ..
            }
        ));
        assert_eq!(h.input(s, input(s, 5, [0, 0])), Err(Fault::Stale));
        for id in 1..=8 {
            h.execute(s, take(s, id)).unwrap();
        }
        for n in 7..14 {
            h.input(s, input(s, n, [100, 0])).unwrap();
        }
        let next = h.admit(s.key).unwrap();
        assert_eq!(h.input(next, input(next, 14, [1, 1])), Err(Fault::Limit));
        assert_eq!(h.execute(next, take(next, 9)), Err(Fault::Limit));
        for _ in 0..13 {
            h.advance_tick().unwrap()
        }
        assert!(matches!(
            h.snapshot(next, 1).unwrap().message,
            Message::Snapshot {
                position: [100, 0],
                processed: 0,
                ..
            }
        ));
        assert_eq!(h.input(next, input(next, 15, [1, 0])), Err(Fault::Stale));
        h.execute(next, take(next, 8)).unwrap();
        assert_eq!(h.inventory(next), Ok(8));
    }
}
