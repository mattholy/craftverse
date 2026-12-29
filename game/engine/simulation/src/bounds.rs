use crate::coords::Block;

/// Per-world vertical metadata, in blocks, with an exclusive upper limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldBounds {
    min: i64,
    end: i64,
}

impl Default for WorldBounds {
    fn default() -> Self {
        Self {
            min: -1024,
            end: 3072,
        }
    }
}

impl WorldBounds {
    pub fn new(min: i64, end: i64) -> Option<Self> {
        (min < end).then_some(Self { min, end })
    }

    pub fn heights(self) -> core::ops::Range<i64> {
        self.min..self.end
    }

    pub fn contains(self, block: Block) -> bool {
        self.heights().contains(&block.0[1])
    }

    /// A vertical stack of occupied cells collides at either world limit.
    /// Never request terrain outside the configured range.
    pub fn collides(
        self,
        feet: Block,
        height: core::num::NonZeroU32,
        mut solid: impl FnMut(Block) -> bool,
    ) -> bool {
        let [x, y, z] = feet.0;
        let Some(top) = y.checked_add(i64::from(height.get())) else {
            return true;
        };
        y < self.min || top > self.end || (y..top).any(|level| solid(Block([x, level, z])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stacks_touch_limits_and_cross_sea_level() {
        let bounds = WorldBounds::default();
        let two = 2.try_into().unwrap();
        for y in [-1025, 3071, 3072, i64::MAX] {
            assert!(bounds.collides(Block([0, y, 0]), two, |_| panic!("outside world")));
        }
        for y in [-1024, -1, 0, 3070] {
            assert!(!bounds.collides(Block([0, y, 0]), two, |_| false));
        }
        assert!(bounds.collides(Block([0, -1, 0]), two, |b| b.0[1] == 0));
        assert!(!bounds.collides(Block([0, -2, 0]), two, |b| b.0[1] == 0));
        assert!(WorldBounds::new(0, 0).is_none());
    }
}
