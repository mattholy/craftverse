use std::{num::NonZeroU32, time::Duration};

const UNITS_PER_TICK: u128 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameReport {
    pub steps: u32,
    /// Whole ticks beyond this frame's budget. Discarded immediately.
    pub dropped_ticks: u128,
    pub dropped_time: Duration,
}

/// Accumulate nanoseconds scaled by TPS so fractional periods never round per frame.
pub struct FixedClock {
    tps: NonZeroU32,
    remainder: u128,
    budget: NonZeroU32,
}

impl Default for FixedClock {
    fn default() -> Self {
        Self::new(NonZeroU32::new(20).unwrap())
    }
}

impl FixedClock {
    pub fn new(tps: NonZeroU32) -> Self {
        Self {
            tps,
            remainder: 0,
            budget: NonZeroU32::new(5).unwrap(),
        }
    }

    pub fn with_budget(mut self, budget: NonZeroU32) -> Self {
        self.budget = budget;
        self
    }

    pub(crate) fn alpha(&self) -> f64 {
        self.remainder as f64 / UNITS_PER_TICK as f64
    }

    pub(crate) fn advance(&mut self, elapsed: Duration) -> FrameReport {
        let units = self.remainder + elapsed.as_nanos() * u128::from(self.tps.get());
        self.remainder = units % UNITS_PER_TICK;
        let due = units / UNITS_PER_TICK;
        let steps = due.min(u128::from(self.budget.get())) as u32;
        let dropped_ticks = due - u128::from(steps);
        let nanos = dropped_ticks * UNITS_PER_TICK / u128::from(self.tps.get());
        FrameReport {
            steps,
            dropped_ticks,
            dropped_time: Duration::new(
                (nanos / UNITS_PER_TICK) as u64,
                (nanos % UNITS_PER_TICK) as u32,
            ),
        }
    }
}
