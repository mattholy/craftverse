use crate::coords::Block;

/// Keep sub-cell precision independent of the world origin.
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    cell: Block,
    fraction: [f64; 3],
}

impl Camera {
    pub fn new(cell: Block, fraction: [f64; 3]) -> Option<Self> {
        fraction
            .iter()
            .all(|v| (0.0..1.0).contains(v))
            .then_some(Self { cell, fraction })
    }

    pub fn relative(&self, block: Block) -> [f32; 3] {
        std::array::from_fn(|i| {
            let delta = i128::from(block.0[i]) - i128::from(self.cell.0[i]);
            (delta as f64 - self.fraction[i]) as f32
        })
    }

    /// Traverse cells along a ray, including the starting cell.
    /// At exact edges/corners cross all tied axes together.
    pub fn pick(
        &self,
        direction: [f64; 3],
        reach: f64,
        mut solid: impl FnMut(Block) -> bool,
    ) -> Option<Block> {
        let [x, y, z] = direction;
        let length = x.hypot(y).hypot(z);
        if !length.is_finite() || length == 0.0 || !reach.is_finite() || reach < 0.0 {
            return None;
        }
        let mut cell = self.cell;
        let mut next = [f64::INFINITY; 3];
        let mut stride = [f64::INFINITY; 3];
        let mut step = [0; 3];
        for (i, d) in direction.into_iter().enumerate() {
            if d == 0.0 {
                continue;
            }
            step[i] = if d > 0.0 { 1 } else { -1 };
            stride[i] = length / d.abs();
            let gap = if d > 0.0 {
                1.0 - self.fraction[i]
            } else {
                self.fraction[i]
            };
            next[i] = if gap == 0.0 { 0.0 } else { gap * stride[i] };
        }
        loop {
            if solid(cell) {
                return Some(cell);
            }
            let distance = next[0].min(next[1]).min(next[2]);
            if distance > reach {
                return None;
            }
            for i in 0..3 {
                if next[i] == distance {
                    cell.0[i] = cell.0[i].checked_add(step[i])?;
                    next[i] += stride[i];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_targets_are_distinct_on_both_sides_of_a_distant_seam() {
        for origin in [0, -1_000_000, 1_000_000, 1_i64 << 55] {
            for (x, fraction) in [(origin - 1, 0.9999999), (origin, 0.0000001)] {
                let camera = Camera::new(Block([x, 0, origin]), [fraction, 0.5, 0.5]).unwrap();
                let target = Block([x, 0, origin - 3]);
                assert_eq!(
                    camera.pick([0., 0., -2.], 2.5, |b| b.0[2] == origin - 3),
                    Some(target)
                );
                assert_eq!(camera.pick([0., 0., -2.], 2.49, |b| b == target), None);
                assert_eq!(camera.relative(target), [-(fraction as f32), -0.5, -3.5]);
            }
        }
    }

    #[test]
    fn handles_corner_crossings_and_invalid_rays() {
        let camera = Camera::new(Block([0; 3]), [0.5; 3]).unwrap();
        assert_eq!(
            camera.pick([-1., 1., 0.], 1., |b| b != camera.cell),
            Some(Block([-1, 1, 0]))
        );
        assert_eq!(camera.pick([0.; 3], 1., |_| true), None);
        assert!(Camera::new(Block([0; 3]), [f64::NAN; 3]).is_none());
    }
}
