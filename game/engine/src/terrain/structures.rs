use super::{Generator, Material};
use crate::{
    coords::{Block, SIDE},
    world::ChunkPos,
};
use std::collections::BTreeMap;

// TODO(CV-08): Keep placement and ownership generic, move the ruin layout into pack data.
/// A stone foundation and four pillars. The center uniquely identifies the ruin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ruin {
    center: Block,
    priority: u64,
}
const RADIUS: i64 = 3;

impl Ruin {
    pub fn center(self) -> Block {
        self.center
    }
    pub fn owner(self) -> ChunkPos {
        self.center.into()
    }

    fn overlaps(self, other: Self) -> bool {
        [0, 2]
            .into_iter()
            .all(|axis| self.center.0[axis].abs_diff(other.center.0[axis]) <= 2 * RADIUS as u64)
    }

    /// Clip a shared plan to the requesting chunk. No neighbor writes.
    pub fn fragment(self, pos: ChunkPos) -> BTreeMap<Block, Material> {
        let [x, y, z] = self.center.0;
        let mut blocks = BTreeMap::new();
        for dx in -RADIUS..=RADIUS {
            for dz in -RADIUS..=RADIUS {
                let top = if dx.abs() == RADIUS && dz.abs() == RADIUS {
                    4
                } else {
                    0
                };
                for dy in 0..=top {
                    let block = Block([x + dx, y + dy, z + dz]);
                    if ChunkPos::from(block) == pos {
                        blocks.insert(block, Material::Masonry);
                    }
                }
            }
        }
        blocks
    }
}

impl Generator {
    fn candidate(&self, i: i64, j: i64) -> Option<Ruin> {
        let rank = self.draw(201, i, j);
        if !rank.is_multiple_of(8) {
            return None;
        }
        let x = i
            .checked_mul(SIDE)?
            .checked_add(((rank >> 8) % 16) as i64)?;
        let z = j
            .checked_mul(SIDE)?
            .checked_add(((rank >> 16) % 16) as i64)?;
        if x.checked_add(RADIUS).is_none()
            || x.checked_sub(RADIUS).is_none()
            || z.checked_add(RADIUS).is_none()
            || z.checked_sub(RADIUS).is_none()
        {
            return None;
        }
        let column = self.column(x, z);
        if column.water.is_some() {
            return None;
        }
        let height = column.height;
        Some(Ruin {
            center: Block([x, height, z]),
            priority: rank,
        })
    }

    /// Local priority maxima win, with coordinates as a deterministic tie-breaker.
    pub fn ruins(&self, pos: ChunkPos) -> Vec<Ruin> {
        let mut plans = Vec::new();
        for i in pos.0.saturating_sub(1)..=pos.0.saturating_add(1) {
            for j in pos.1.saturating_sub(1)..=pos.1.saturating_add(1) {
                let Some(candidate) = self.candidate(i, j) else {
                    continue;
                };
                let [x, _, z] = candidate.center.0;
                if !((x - RADIUS).div_euclid(SIDE)..=(x + RADIUS).div_euclid(SIDE)).contains(&pos.0)
                    || !((z - RADIUS).div_euclid(SIDE)..=(z + RADIUS).div_euclid(SIDE))
                        .contains(&pos.1)
                {
                    continue;
                }
                let shadowed = (i - 1..=i + 1).any(|a| {
                    (j - 1..=j + 1).any(|b| {
                        self.candidate(a, b).is_some_and(|r| {
                            candidate.overlaps(r)
                                && (r.priority, r.center) > (candidate.priority, candidate.center)
                        })
                    })
                });
                if !shadowed {
                    plans.push(candidate);
                }
            }
        }
        plans
    }
}

impl Generator {
    pub fn populated_section(
        &self,
        section: crate::coords::Section,
        map: impl Fn(Material) -> crate::world::Voxel,
    ) -> Option<crate::world::SectionData> {
        let mut data = self.section(section, &map)?;
        let [x, _, z] = section.0;
        let pos = ChunkPos(x, z);
        for ruin in self.ruins(pos) {
            for (block, material) in ruin.fragment(pos) {
                let (s, local) = block.split();
                if s == section {
                    data.set(local, Some(map(material)));
                }
            }
        }
        Some(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflicting_candidates_cannot_both_win() {
        let g = Generator::new(42);
        for i in -128..128 {
            for j in -128..128 {
                if let (Some(a), Some(b)) = (g.candidate(i, j), g.candidate(i + 1, j))
                    && a.overlaps(b)
                {
                    let loser = if (a.priority, a.center) < (b.priority, b.center) {
                        a
                    } else {
                        b
                    };
                    assert!(!g.ruins(loser.owner()).contains(&loser));
                    return;
                }
            }
        }
        panic!("fixture has no conflict");
    }
}
