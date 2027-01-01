//! Terrain lenses and cavern clusters share height profiles. Cell phase
//! varies per salt so deposits can straddle chunk seams.
use super::{Algorithm, CavernForm, Dimension, DimensionType, StableId};
use crate::{
    coords::Block,
    terrain::{Column, Generator, Material},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

mod deposits;
pub use deposits::CavernDeposits;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Vein {
    salt: u32,
    pub(super) block: StableId,
    pub(super) deep_block: Option<StableId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hosts: Option<Vec<Material>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    double_in: Option<CavernForm>,
    profile: Vec<(i64, u16)>,
    min_surface: Option<i64>,
    #[serde(default)]
    buried: u8,
}

impl DimensionType {
    pub(super) fn valid_geology(&self) -> bool {
        let inside = |y| (self.bounds[0]..self.bounds[1]).contains(&y);
        let mut salts = BTreeSet::new();
        (self.algorithm == Algorithm::Terrain || (self.highlands.is_none() && self.deep.is_none()))
            && self
                .highlands
                .is_none_or(|h| h.valid() && inside(i64::from(h.ceiling)))
            && self
                .deep
                .as_ref()
                .is_none_or(|(y, id)| inside(*y) && id.kind() == "block")
            && self.materials.iter().all(|(_, id)| id.kind() == "block")
            && self.veins.len()
                <= match self.algorithm {
                    Algorithm::Terrain => 32,
                    Algorithm::Cavern => 8,
                    _ => 0,
                }
            && self.veins.iter().all(|v| {
                v.block.kind() == "block"
                    && v.deep_block.as_ref().is_none_or(|id| id.kind() == "block")
                    && salts.insert(v.salt)
                    && match self.algorithm {
                        Algorithm::Terrain => {
                            matches!(v.radius, Some(1..=3))
                                && v.size.is_none()
                                && v.hosts.is_none()
                                && v.double_in.is_none()
                        }
                        Algorithm::Cavern => v.valid_deposit(),
                        _ => false,
                    }
                    && v.buried <= 100
                    && (v.deep_block.is_none() || self.deep.is_some())
                    && v.min_surface.is_none_or(inside)
                    && (2..=12).contains(&v.profile.len())
                    && v.profile.windows(2).all(|p| p[0].0 < p[1].0)
                    && v.profile
                        .iter()
                        .all(|&(y, chance)| inside(y) && chance <= 1000)
            })
    }
}
impl Vein {
    fn chance(&self, y: i64) -> i64 {
        let Some(&[(lo, a), (hi, b)]) =
            self.profile.windows(2).find(|p| p[0].0 <= y && y <= p[1].0)
        else {
            return 0;
        };
        i64::from(a) + (i64::from(b) - i64::from(a)) * (y - lo) / (hi - lo)
    }
    fn contains(&self, g: Generator, Block([x, y, z]): Block) -> bool {
        let salt = u64::from(self.salt);
        let phase = salt.wrapping_mul(0x517cc1b727220a95);
        let axis = |value: i64, n: u32| value.wrapping_add(((phase >> n) & 7) as i64);
        let (u, v, w) = (axis(x, 0), axis(y, 8), axis(z, 16));
        let center = y - v.rem_euclid(8) + 4;
        let chance = self.chance(center);
        if chance <= 0 || y < self.profile[0].0 || y > self.profile.last().unwrap().0 {
            return false;
        }
        let domain =
            (0xa713000000000000 | salt) ^ (v.div_euclid(8) as u64).wrapping_mul(0x9e3779b97f4a7c15);
        let bits = g.draw(domain, u.div_euclid(8), w.div_euclid(8));
        if bits % 1000 >= chance as u64 {
            return false;
        }
        let r = i64::from(self.radius.expect("terrain vein"));
        let delta =
            |p: i64, n: u32| p.rem_euclid(8) - r - ((bits >> n) % ((8 - 2 * r) as u64)) as i64;
        let (dx, dy, dz) = (delta(u, 16), delta(v, 24), delta(w, 32));
        // Taper along one axis and roughen only the outer shell.
        let radial = dx * dx
            + dy * dy
            + dz * dz
            + if bits & (1 << 45) == 0 {
                dy * dy
            } else {
                dx * dx
            };
        radial <= r * r || (radial <= r * r + 1 && g.draw(domain ^ 1, x, z).is_multiple_of(3))
    }
}
impl<'a> Dimension<'a> {
    /// Stable ID for a solid substrate voxel. Call only after testing for
    /// water, air, cave lining and the surface layers.
    pub fn substrate(&self, c: Column, at: Block) -> Option<&'a StableId> {
        self.ore_at(c, at).or_else(|| {
            self.kind
                .deep
                .as_ref()
                .filter(|(y, _)| at.0[1] <= *y)
                .map(|(_, id)| id)
        })
    }

    pub(super) fn ore_at(&self, c: Column, at: Block) -> Option<&'a StableId> {
        if self.kind.algorithm != Algorithm::Terrain {
            return None;
        }
        let Block([x, y, z]) = at;
        let g = self.generator;
        let deep = self.kind.deep.as_ref().filter(|(level, _)| y <= *level);
        for v in &self.kind.veins {
            if v.min_surface.is_some_and(|h| c.height < h) || !v.contains(g, at) {
                continue;
            }
            if v.buried > 0
                && g.draw(0x7130000000000000 ^ u64::from(v.salt) ^ y as u64, x, z) % 100
                    < u64::from(v.buried)
                && [
                    [0, 1, 0],
                    [0, -1, 0],
                    [1, 0, 0],
                    [-1, 0, 0],
                    [0, 0, 1],
                    [0, 0, -1],
                ]
                .into_iter()
                .any(|[dx, dy, dz]| {
                    let col = if dx == 0 && dz == 0 {
                        c
                    } else {
                        g.column(x + dx, z + dz)
                    };
                    g.layer(col, Block([x + dx, y + dy, z + dz])).is_none()
                })
            {
                continue;
            }
            return Some(deep.and(v.deep_block.as_ref()).unwrap_or(&v.block));
        }
        None
    }
}
