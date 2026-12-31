//! One recipe for both collidable voxels and distant silhouettes.
use super::*;
pub(super) struct BoxPart {
    pub min: [i64; 3],
    pub size: [i64; 3],
    pub material: usize,
}

impl Play {
    // TODO(CV-04): Supply these prototype shapes and materials through the template.
    pub(super) fn landmarks(&self, pos: ChunkPos) -> Vec<BoxPart> {
        let (dx, dz) = (pos.0 - self.home.0, pos.1 - self.home.1);
        let x = pos.0 * SIDE + 8;
        let z = pos.1 * SIDE + 8;
        if (dx, dz) == (0, 0) {
            return vec![];
        }
        let c = self.generator.column(x, z);
        let y = c.height + 1;
        let mut parts = vec![];
        let mut add = |u, v, w, size, material| {
            parts.push(BoxPart {
                min: [x + u, y + v, z + w],
                size,
                material,
            })
        };
        match (dx, dz) {
            (3, 0) => {
                // Suspended walkway with open space below its deck.
                for w in [-7, 5] {
                    add(-1, -6, w, [2, 14, 2], 9);
                }
                add(-2, 7, -7, [4, 1, 14], 5);
                for u in [-2, 1] {
                    add(u, 8, -7, [1, 1, 14], 7);
                }
            }
            (3, 1) => {
                for w in [-6, 3] {
                    add(-4, -5, w, [9, 11, 3], 1);
                }
                add(-4, 6, -6, [9, 2, 12], 1);
                add(-2, 8, -4, [6, 2, 8], 0);
                add(4, -5, -3, [1, 11, 6], 9);
            }
            (4, -1) => {
                add(-3, -5, -3, [6, 18, 6], 3);
                add(-4, 13, -4, [8, 1, 8], 9);
                add(-2, 14, -2, [4, 3, 4], 8);
                for i in 0..4 {
                    add(i - 4, 17 + i, i - 4, [8 - i * 2, 1, 8 - i * 2], 7);
                }
            }
            _ if c.water.is_none() && (pos.0 * 7 + pos.1 * 13).rem_euclid(5) < 2 => {
                add(0, -1, 0, [1, 7, 1], 5);
                add(-2, 4, -2, [5, 2, 5], 6);
                add(-1, 6, -1, [3, 2, 3], 6);
            }
            _ => {}
        }
        parts
    }
}
