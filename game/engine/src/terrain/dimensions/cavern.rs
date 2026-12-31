use super::{Dimension, Environment, Habitat, Sample};
use crate::{coords::Block, terrain::Material};

impl<'a> Dimension<'a> {
    pub(super) fn cavern_floor(&self, x: i64, z: i64) -> (i64, i32) {
        let level = self.kind.lava_level.unwrap();
        let g = &self.generator;
        let variation = (g.field(600, x, z, 240) * 1000.0) as i32;
        let pillars = if variation <= 199 {
            (g.draw(601, x.div_euclid(7), z.div_euclid(7)) % 60) as i64
        } else {
            0
        };
        let floor = level - 64 + (g.field(602, x, z, 150) * 144.0) as i64 + pillars;
        (floor, variation)
    }

    /// Bottom of solid roof, and optional top of a ten-block shelf.
    pub fn ceiling(&self, x: i64, z: i64) -> Option<(i64, Option<i64>)> {
        let level = self.kind.lava_level?;
        let g = &self.generator;
        let roof = self.kind.bounds[1] - 12 - (g.field(603, x, z, 160) * 46.0) as i64;
        let shelf = level + 155 + (g.field(604, x, z, 112) * 18.0) as i64;
        let bridge = g.field(605, x, z, 175) > 0.52;
        Some((roof, bridge.then_some(shelf)))
    }
    pub(super) fn cavern(&self, at: Block) -> Sample<'a> {
        let [x, y, z] = at.0;
        let (floor, variation) = self.cavern_floor(x, z);
        let level = self.kind.lava_level.unwrap();
        let (roof, shelf) = self.ceiling(x, z).unwrap();
        let e = Environment {
            habitat: Habitat::Cavern,
            temperature: 650 + variation / 3,
            moisture: 0,
            elevation: y as i32,
            depth: 0,
            variation,
        };
        let biome = self.select(at, e);
        let material = if y == floor || shelf == Some(y) {
            Some(biome.and_then(|b| b.surface).unwrap_or(Material::Basalt))
        } else if y >= roof || y < floor || shelf.is_some_and(|s| (s - 9..s).contains(&y)) {
            Some(Material::Basalt)
        } else if y <= level {
            Some(Material::Lava)
        } else {
            None
        };
        Sample {
            at,
            environment: e,
            biome,
            material,
        }
    }

    /// Return a two-block clearance above a dry, nearly level 3x3 landing.
    pub fn safe_entry(&self) -> Option<Block> {
        let solid = |m| !matches!(m, None | Some(Material::Water | Material::Lava));
        for z in (-128..=128).step_by(8) {
            for x in (-128..=128).step_by(8) {
                let Some(s) = self.surface(x, z) else {
                    continue;
                };
                let y = s.at.0[1];
                if !solid(s.material) {
                    continue;
                }
                let safe = (x - 1..=x + 1).all(|a| {
                    (z - 1..=z + 1).all(|b| {
                        let at = |h| self.sample(Block([a, h, b]));
                        at(y).is_some_and(|s| solid(s.material))
                            && [y + 1, y + 2]
                                .into_iter()
                                .all(|h| at(h).is_some_and(|s| s.material.is_none()))
                    })
                });
                if safe {
                    return Some(Block([x, y + 1, z]));
                }
            }
        }
        None
    }
}
