use super::*;
use std::collections::VecDeque;
struct Sample {
    seq: u64,
    tick: u64,
    arrived: u64,
    position: [i64; 2],
}
/// Render-only timeline for a single remote entity. Local times are monotonic milliseconds.
pub struct RemoteView {
    binding: (u64, Scope, u64),
    tick_ms: u32,
    samples: VecDeque<Sample>,
    jitter: f64,
    cursor: f64,
}
impl RemoteView {
    pub fn new(session: u64, scope: Scope, entity: u64, tick_ms: std::num::NonZeroU32) -> Self {
        Self {
            binding: (session, scope, entity),
            tick_ms: tick_ms.get(),
            samples: VecDeque::new(),
            jitter: 0.,
            cursor: 0.,
        }
    }
    pub fn rebind(&mut self, session: u64, scope: Scope, entity: u64) {
        self.binding = (session, scope, entity);
        self.samples.clear();
        self.jitter = 0.;
        self.cursor = 0.;
    }
    pub fn delay_ms(&self) -> f64 {
        let period = f64::from(self.tick_ms);
        (2. * period + 2. * self.jitter).min(5. * period)
    }
    pub fn push(&mut self, f: Frame, arrived: u64) -> Result<(), Fault> {
        let Message::Snapshot {
            entity,
            sequence,
            tick,
            position,
            ..
        } = f.message
        else {
            return Err(Fault::Invalid);
        };
        if self.binding != (f.session, f.scope, entity) {
            return Err(Fault::Stale);
        }
        if let Some(last) = self.samples.back() {
            if sequence <= last.seq || tick <= last.tick || arrived < last.arrived {
                return Err(Fault::Stale);
            }
            let expected = (tick - last.tick) as f64 * f64::from(self.tick_ms);
            let deviation = ((arrived - last.arrived) as f64 - expected).abs();
            self.jitter += (deviation - self.jitter) / 8.;
        }
        if self.samples.len() == 16 {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            seq: sequence,
            tick,
            position,
            arrived,
        });
        Ok(())
    }
    pub fn render(&mut self, now: u64) -> Option<[f64; 2]> {
        let last = self.samples.back()?;
        let elapsed = now.saturating_sub(last.arrived) as f64;
        let target = last.tick as f64 + (elapsed - self.delay_ms()) / f64::from(self.tick_ms);
        // Never rewind the render clock when jitter rises. Coast for at most two ticks.
        self.cursor = self.cursor.max(target).min(last.tick as f64 + 2.);
        let first = self.samples.front()?;
        if self.cursor <= first.tick as f64 || self.samples.len() == 1 {
            return Some(first.position.map(|v| v as f64));
        }
        let i = self
            .samples
            .iter()
            .position(|s| s.tick as f64 >= self.cursor)
            .unwrap_or(self.samples.len() - 1);
        let (a, b) = (&self.samples[i - 1], &self.samples[i]);
        let t = (self.cursor - a.tick as f64) / (b.tick - a.tick) as f64;
        Some(std::array::from_fn(|axis| {
            let x = a.position[axis] as f64;
            x + (b.position[axis] as f64 - x) * t
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jitter_late_updates_and_bounded_freeze() {
        let mut view = RemoteView::new(1, Scope::default(), 7, 50.try_into().unwrap());
        let f = |tick| {
            Frame::new(
                1,
                Scope::default(),
                Message::Snapshot {
                    entity: 7,
                    sequence: tick,
                    tick,
                    processed: 0,
                    position: [tick as i64 * 10, 0],
                },
            )
        };
        for t in 1..=4 {
            view.push(f(t), t * 50).unwrap()
        }
        assert_eq!(view.render(225), Some([25., 0.]));
        assert_eq!(view.push(f(3), 230), Err(Fault::Stale));
        view.push(f(6), 370).unwrap();
        assert!(view.delay_ms() > 100.);
        assert_eq!(view.render(700), Some([80., 0.]));
        assert_eq!(view.render(9000), Some([80., 0.]));
        view.rebind(2, Scope::default(), 7);
        assert_eq!(view.render(9000), None);
        assert_eq!(view.push(f(7), 9010), Err(Fault::Stale));
    }
}
