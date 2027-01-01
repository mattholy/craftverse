//! Finite, inclusive vertical runs. Section sampling and playable chunks must
//! agree on both sides of an overhang, even hundreds of blocks below a summit.
use super::{Algorithm, Dimension, DimensionType};
use crate::{coords::Block, terrain::Material};

impl DimensionType {
    pub(super) fn valid_relief(&self) -> bool {
        let [low, end] = self.bounds;
        if self.algorithm != Algorithm::Empty
            && (self.bounds.iter().any(|n| n.unsigned_abs() >= 1 << 29) || (end - low) > 16384)
        {
            return false;
        }
        if !matches!(self.algorithm, Algorithm::Cavern | Algorithm::Islands) {
            return self.archipelago.is_none()
                && self.vaults.is_none()
                && self.lava_level.is_none()
                && self.materials.is_empty();
        }
        // Playable coordinates are fixed point and a complete stack must fit
        // in the section job budget. Reject extreme values before subtraction.
        if end - low < 8
            || self.materials.len() > 64
            || self
                .materials
                .iter()
                .enumerate()
                .any(|(i, (m, _))| self.materials[..i].iter().any(|(n, _)| m == n))
        {
            return false;
        }
        match self.algorithm {
            Algorithm::Cavern => {
                self.archipelago.is_none()
                    && !self.precipitation
                    && self.lava_level.is_some_and(|y| {
                        (low + 100..=end - 240).contains(&y)
                            && self.vaults.is_none_or(|v| v.valid(self.bounds, y))
                    })
            }
            Algorithm::Islands => {
                self.vaults.is_none()
                    && self.lava_level.is_none()
                    && self.archipelago.is_none_or(|a| a.valid(self.bounds))
            }
            _ => false,
        }
    }
}

impl Dimension<'_> {
    /// Emits the entire solid/liquid profile, excluding surface vegetation,
    /// deposits and player edits. Terrain has a separate geological sampler.
    pub fn visit_relief(&self, x: i64, z: i64, mut visit: impl FnMut(i64, i64, Material)) {
        match self.kind.algorithm {
            Algorithm::Cavern => {
                for (lo, hi, m) in self.cavern_column(x, z).spans() {
                    visit(lo, hi, m);
                }
            }
            Algorithm::Islands => {
                if let Some(island @ (lo, hi, _)) = self.island(x, z) {
                    if lo < hi {
                        visit(lo, hi - 1, Material::Starstone);
                    }
                    if let Some(m) = self.sky_at(Block([x, hi, z]), Some(island)).material {
                        visit(hi, hi, m);
                    }
                }
            }
            Algorithm::Empty | Algorithm::Terrain => {}
        }
    }

    /// Search outwards from the origin. Never level or stamp a landing.
    pub fn safe_entry(&self) -> Option<Block> {
        if self.kind.algorithm == Algorithm::Empty {
            return None;
        }
        let solid = |m| !matches!(m, None | Some(Material::Water | Material::Lava));
        let check = |x: i64, z: i64, y: i64| {
            (x - 1..=x + 1).all(|a| {
                (z - 1..=z + 1).all(|b| {
                    if self.kind.algorithm == Algorithm::Cavern {
                        let c = self.cavern_column(a, b);
                        return solid(c.material(y))
                            && c.material(y) != Some(Material::Magma)
                            && c.material(y + 1).is_none()
                            && c.material(y + 2).is_none();
                    }
                    let sample = |h| self.sample(Block([a, h, b]));
                    sample(y).is_some_and(|s| solid(s.material))
                        && [y + 1, y + 2]
                            .into_iter()
                            .all(|h| sample(h).is_some_and(|s| s.material.is_none()))
                })
            })
        };
        // Prefer the first habitable gallery beside the sea. Keep a nearby
        // shelf as a fallback when the origin lies over a broad basin.
        let mut fallback = None;
        for r in 0i64..=32 {
            if r > 8 && fallback.is_some() {
                return fallback;
            }
            for i in -r..=r {
                for j in -r..=r {
                    if i.abs().max(j.abs()) != r {
                        continue;
                    }
                    let (x, z) = (i * 8, j * 8);
                    if self.kind.algorithm == Algorithm::Cavern {
                        let c = self.cavern_column(x, z);
                        for (_, y, m) in c.spans() {
                            let low = y <= self.kind.lava_level? + 64;
                            if (low || fallback.is_none())
                                && solid(Some(m))
                                && c.material(y + 1).is_none()
                                && y + 2 < self.kind.bounds[1]
                                && check(x, z, y)
                            {
                                let landing = Some(Block([x, y + 1, z]));
                                if low || r >= 8 {
                                    return landing;
                                }
                                fallback = landing;
                                break;
                            }
                        }
                    } else if let Some(s) = self.surface(x, z)
                        && solid(s.material)
                        && check(x, z, s.at.0[1])
                    {
                        return Some(Block([x, s.at.0[1] + 1, z]));
                    }
                }
            }
        }
        None
    }
}
