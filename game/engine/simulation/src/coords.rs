//! Right-handed XYZ in blocks. +X east, +Y up, +Z south.
pub const SIDE: i64 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Block(pub [i64; 3]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Section(pub [i64; 3]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local([u8; 3]);

impl Block {
    pub fn split(self) -> (Section, Local) {
        (
            Section(self.0.map(|v| v.div_euclid(SIDE))),
            Local(self.0.map(|v| v.rem_euclid(SIDE) as u8)),
        )
    }
}

impl Local {
    pub fn new(xyz: [u8; 3]) -> Option<Self> {
        xyz.iter()
            .all(|&v| i64::from(v) < SIDE)
            .then_some(Self(xyz))
    }

    pub fn xyz(self) -> [u8; 3] {
        self.0
    }

    /// X varies fastest, then Z, then Y.
    pub fn index(self) -> usize {
        let [x, y, z] = self.0.map(usize::from);
        x + SIDE as usize * (z + SIDE as usize * y)
    }
}

impl Section {
    pub fn block(self, local: Local) -> Option<Block> {
        let mut xyz = self.0;
        for (v, offset) in xyz.iter_mut().zip(local.0) {
            *v = v.checked_mul(SIDE)?.checked_add(i64::from(offset))?;
        }
        Some(Block(xyz))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_boundaries_round_trip_on_every_axis() {
        for (v, section, offset) in [
            (-17, -2, 15),
            (-16, -1, 0),
            (-15, -1, 1),
            (-1, -1, 15),
            (0, 0, 0),
            (1, 0, 1),
            (15, 0, 15),
            (16, 1, 0),
            (17, 1, 1),
        ] {
            for axis in 0..3 {
                let mut block = Block([0; 3]);
                block.0[axis] = v;
                let (s, l) = block.split();
                assert_eq!(s.0[axis], section);
                assert_eq!(l.xyz()[axis], offset);
                assert_eq!(s.block(l), Some(block));
            }
        }
        let b = Block([i64::MIN, -1, i64::MAX]);
        let (s, l) = b.split();
        assert_eq!(s.block(l), Some(b));
        assert_eq!(Section([i64::MAX; 3]).block(l), None);
    }

    #[test]
    fn dense_indices_cover_one_section_once() {
        let mut index = 0;
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    assert_eq!(Local::new([x, y, z]).unwrap().index(), index);
                    index += 1;
                }
            }
        }
        assert!(Local::new([0, 16, 0]).is_none());
    }
}
