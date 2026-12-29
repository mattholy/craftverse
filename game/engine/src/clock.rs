use std::{num::NonZeroU32, time::Duration};

const UNITS_PER_TICK: u128 = 1_000_000_000;

/// Accumulate nanoseconds scaled by TPS so fractional periods never round per frame.
pub struct FixedClock {
    tps: NonZeroU32,
    remainder: u128,
}

impl Default for FixedClock {
    fn default() -> Self {
        Self::new(NonZeroU32::new(20).unwrap())
    }
}

impl FixedClock {
    pub fn new(tps: NonZeroU32) -> Self {
        Self { tps, remainder: 0 }
    }

    pub(crate) fn advance(&mut self, elapsed: Duration) -> u128 {
        let units = self.remainder + elapsed.as_nanos() * u128::from(self.tps.get());
        self.remainder = units % UNITS_PER_TICK;
        units / UNITS_PER_TICK
    }
}
