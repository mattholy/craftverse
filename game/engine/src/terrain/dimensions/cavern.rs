//! The same vertical runs feed point samples, sparse sections and the playable
//! world. Work per column depends on the number of vaults, not the world height.
use super::{Dimension, Environment, Habitat, Sample};
use crate::{
    coords::Block,
    terrain::{Generator, Material, region::ramp},
};
use serde::{Deserialize, Serialize};

mod climate;
pub use climate::{CavernBiome, CavernForm};

// Each shelf has a core and two exposed faces. Leave room for the floor,
// the ocean/fall, the two crusts and the permanent roof.
const MAX_RUNS: usize = 3 * MAX_TIERS + 8;
const MAX_TIERS: usize = 8;

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Vaults {
    pub scale: u16,
    pub tiers: u8,
    pub crust: u8,
}

impl Vaults {
    pub(super) fn valid(&self, [min, end]: [i64; 2], level: i64) -> bool {
        (64..=2048).contains(&self.scale)
            && (1..=MAX_TIERS as u8).contains(&self.tiers)
            && (1..=16).contains(&self.crust)
            && min < level
            && level < end
            && min.abs_diff(level) >= 100
            && end.abs_diff(level) >= 240.max(u64::from(self.tiers) * 48)
    }

    fn scaled(height: i64) -> Self {
        Self {
            scale: (height / 4).clamp(96, 512) as u16,
            tiers: (height / 360).clamp(1, MAX_TIERS as i64) as u8,
            crust: 5,
        }
    }
}

pub struct CavernColumn {
    /// Highest rock of the connected floor, before any lava cover.
    pub floor: i64,
    pub variation: i32,
    temperature: i32,
    moisture: i32,
    runs: [(i64, i64, Material); MAX_RUNS],
    len: usize,
}

impl CavernColumn {
    /// Ordered, inclusive geological runs, before veins and decoration.
    pub fn spans(&self) -> impl Iterator<Item = (i64, i64, Material)> + '_ {
        self.runs[..self.len].iter().copied()
    }

    pub fn material(&self, y: i64) -> Option<Material> {
        self.spans()
            .find(|&(lo, hi, _)| (lo..=hi).contains(&y))
            .map(|(_, _, m)| m)
    }

    fn push(&mut self, lo: i64, hi: i64, m: Material) {
        if lo <= hi {
            debug_assert!(self.len == 0 || self.runs[self.len - 1].1 < lo);
            self.runs[self.len] = (lo, hi, m);
            self.len += 1;
        }
    }

    pub(super) fn environment(&self, y: i64) -> Environment {
        Environment {
            habitat: Habitat::Cavern,
            temperature: self.temperature,
            moisture: self.moisture,
            elevation: y as i32,
            depth: 0,
            variation: self.variation,
        }
    }
}

// Each potential source belongs to a world-space cell. Keep its entire mouth
// inside the cell so a fall can cross a chunk seam without consulting a neighbour.
fn vent(g: &Generator, x: i64, z: i64, scale: i64) -> bool {
    let width = (scale / 4).max(32);
    let bits = g.draw(620, x.div_euclid(width), z.div_euclid(width));
    if !bits.is_multiple_of(3) {
        return false;
    }
    let radius = i64::from((bits >> 8).is_multiple_of(5));
    let offset = |v: i64, shift: u32| {
        v.rem_euclid(width) - 4 - ((bits >> shift) % (width - 8) as u64) as i64
    };
    let dx = offset(x, 16);
    let dz = offset(z, 40);
    dx * dx + dz * dz <= radius * radius
}

impl<'a> Dimension<'a> {
    /// For Cavern dimensions. The rock bands widen into buttresses and merge
    /// with one another, the shore or the ceiling before surfaces are painted.
    pub fn cavern_column(&self, x: i64, z: i64) -> CavernColumn {
        let level = self.kind.lava_level.expect("Cavern lava_level");
        let [min, end] = self.kind.bounds;
        let height = end - level;
        let v = self.kind.vaults.unwrap_or_else(|| Vaults::scaled(height));
        let scale = i64::from(v.scale);
        let g = &self.generator;
        // Warp the shared fault field and its branches in local coordinates.
        // This avoids a loss of precision at the edge of the horizontal world.
        let warp = |k| (g.field(k, x, z, scale / 3) - 0.5) * scale as f64 * 0.24;
        let shift = [warp(606), warp(607)];
        let noise = |k, span| g.shifted_field(k, x, z, span, shift);
        let variation = (noise(600, 2 * scale / 3) * 1000.) as i32;
        // Independent low-frequency air masses, with shared distortion and
        // a small amount of noise at the border. Same units as climate points.
        let climate = |k| {
            let value = noise(k, scale) - 0.5
                + 0.43 * (noise(k + 1, scale / 3) - 0.5)
                + 0.12 * (noise(k + 2, scale / 12) - 0.5);
            (value * 1630.).round().clamp(-1000., 1000.) as i32
        };
        let mut column = CavernColumn {
            floor: level,
            variation,
            temperature: climate(680),
            moisture: climate(684),
            runs: [(0, 0, Material::CavernRock); MAX_RUNS],
            len: 0,
        };
        let crust = u64::from(v.crust);
        let bottom = min + 1 + (g.draw(608, x, z) % crust) as i64;
        let top = end - 1 - (g.draw(609, x, z) % crust) as i64;
        let (biome, influence) =
            self.select_cavern(Block([x, level, z]), column.environment(level));
        let form = biome.and_then(|b| b.cavern).map(|c| c.form);
        let blend = |f| if form == Some(f) { influence } else { 0. };
        let valley = blend(CavernForm::Valley);
        let delta = blend(CavernForm::Columns);
        let grove = blend(CavernForm::Grove);

        // Grow the number of galleries with the available headroom. Scale
        // the lava shore and the lowest vault separately: these are walked on.
        let pitch = height as f64 / (f64::from(v.tiers) + 1.);
        let near = pitch.min(192.);
        let spine = noise(601, scale / 2);
        let detail = noise(610, (scale / 16).max(6)) - 0.5;
        let grit = g.field(615, x, z, 5) - 0.5;
        let shore = noise(602, scale * 2 / 3) - 0.445
            + 0.48 * (noise(611, scale / 4) - 0.5)
            + 0.23 * detail
            + 0.075 * grit;
        let scarp = ramp((spine + 0.18 * detail - 0.58) * 3.8);
        let channel = ramp((-shore - 0.08) * 2.5);
        let ridge = (0.145 * scarp + 0.064 * (noise(616, scale / 9) - 0.5))
            * (1. - 0.62 * valley - 0.48 * grove);
        let plain = near * (0.32 * shore + ridge + 0.014 * grit + 0.048 * grove)
            - channel * (level - min) as f64 * 0.70;
        // Small interlocking plugs with separate, mostly level tops. The
        // underlying hollows flood up to the same sea plane as the coast.
        let mut relief = plain;
        if delta > 0. {
            let fractures = g.field(612, x, z, 4);
            let ledge = g.field(617, x, z, 11);
            let steps = ((fractures * 0.55 + ledge * 0.45 - 0.40) * 12.).floor();
            let delta_height = near * (shore * 0.16 + 0.075 * scarp - 0.008) + steps * 2.1
                - channel * (level - min) as f64 * 0.58;
            relief += delta * (delta_height - plain);
        }
        let bed = (level + relief.round() as i64).max(bottom + 1);
        let bend = noise(613, scale) - 0.5;
        let teeth = ramp((noise(614, scale / 4) - 0.53) * 3.);
        let roof = end
            - i64::from(v.crust)
            - 1
            - (pitch * (0.16 + 0.35 * noise(603, scale) + 0.35 * teeth + detail * 0.09)) as i64;
        let mut bands = [(bottom, bed); MAX_TIERS + 1];
        let mut n = 1;
        // Thick, folded bands pinch out into arches. A common fault can
        // open a shaft across several tiers or connect them with a pier.
        let fault = noise(618, scale / 2) + detail * 0.15;
        let pier = ramp(5.2 * (spine + 0.24 * detail - 0.725));
        for tier in 0..v.tiers {
            let k = 630 + u64::from(tier) * 4;
            let branch = noise(k, scale / 3);
            let fine = noise(k + 1, scale / 9) - 0.5;
            let lower = tier == 0;
            let density = 0.70 * branch + 0.30 * fault + 0.30 * fine + 0.09 * detail + 0.035 * grit
                - if lower { 0.22 } else { 0.395 };
            if density <= 0. {
                continue;
            }
            let dip = noise(k + 2, scale * 2 / 3) - 0.5;
            let width = density.sqrt();
            let (foot, crown) = if lower {
                // A low, continuous underside near sea level, with a thicker
                // roof on the inland side and a larger void in open valleys.
                let center = near * (0.49 + 0.20 * bend + 0.30 * dip + 0.13 * fine + 0.08 * valley);
                let sag = near
                    * (0.28 * width
                        + 0.42 * pier * ramp(density * 5.)
                        + 0.075 * detail
                        + 0.026 * grit
                        + 0.045 * teeth);
                (center - sag, center + (near * 0.24 + pitch * 0.16) * width)
            } else {
                let axis = f64::from(tier) + 0.64 + 0.34 * bend + 0.42 * dip + 0.135 * fine;
                let root = pier * ramp(density * 4.);
                (
                    pitch * (axis - width * (0.36 + 0.24 * branch) - 0.69 * root - 0.065 * detail),
                    pitch * (axis + width * (0.26 + 0.17 * fine) + 0.30 * root + 0.022 * grit),
                )
            };
            let lo = level + foot.round() as i64;
            let hi = level + crown.round() as i64;
            if hi >= lo {
                bands[n] = (if lo <= level { bottom } else { lo }, hi);
                n += 1;
            }
        }
        // Merge in altitude order. In a tightly pinched gallery keep a narrow
        // fissure under the roof, even if all ledges join the same buttress.
        bands[..n].sort_unstable_by_key(|&(lo, _)| lo);
        let mut last = 0;
        for i in 1..n {
            let (lo, hi) = bands[i];
            if lo <= bands[last].1 + 1 {
                bands[last].1 = bands[last].1.max(hi);
            } else {
                last += 1;
                bands[last] = (lo, hi);
            }
        }
        let mut roof_start = roof;
        while last > 0 && bands[last].1 + 1 >= roof_start {
            roof_start = roof_start.min(bands[last].0);
            last -= 1;
        }
        column.floor = bands[0].1.min(roof_start - 4);
        bands[0].1 = column.floor;
        column.push(min, bottom - 1, Material::Bedrock);
        // Some packages vary rules by elevation. A uniform climate map only
        // requires one lookup, even with the maximum number of ledges.
        let layered = self
            .rules
            .iter()
            .any(|b| b.elevation.is_some() || b.cavern.is_none());
        let patch = noise(619, 12) + grit * 0.31;
        let scatter = noise(623, 7) + grit * 0.25;
        let basalt_pier = valley > 0.3 && noise(624, 15) + 0.14 * grit > 0.89;
        let mut lining = Material::CavernRock;
        for (i, &(lo, hi)) in bands[..=last].iter().enumerate() {
            let rule = if layered {
                self.select(Block([x, hi, z]), column.environment(hi))
            } else {
                biome
            };
            let mut surface = rule.and_then(|b| b.surface).unwrap_or(Material::CavernRock);
            let mut core = if surface == Material::Basalt {
                surface
            } else {
                Material::CavernRock
            };
            let mut cap = 1;
            let mut underside = core;
            let ceiling = if i == last {
                roof_start
            } else {
                bands[i + 1].0
            };
            if let Some(c) = rule.and_then(|b| b.cavern) {
                let near_lava = (hi - level).abs() <= 4;
                let flood = hi < level;
                let alt = c.patch.unwrap_or(surface);
                match c.form {
                    CavernForm::Columns => {
                        if patch > 0.56 {
                            core = alt;
                        }
                        if scatter > 0.78 || (patch > 0.6 && scatter > 0.34) {
                            surface = alt;
                        }
                        underside = core;
                        // Exposed plugs and plates also cover pockets of the
                        // parent rock. Do not turn the entire crust into plugs.
                        if patch < 0.46 {
                            core = Material::CavernRock;
                        }
                        cap = 3;
                    }
                    CavernForm::Valley => {
                        if patch + 0.10 * detail > 0.49 {
                            surface = alt;
                        }
                        underside = if scatter > 0.45 { alt } else { surface };
                        cap = 4;
                    }
                    CavernForm::Grove => {
                        // Live turf needs air above. Submerged beds, bare
                        // outcrops and tight cracks expose the parent stone.
                        if flood || ceiling - hi < 3 || patch > 0.80 {
                            surface = core;
                        }
                    }
                    CavernForm::Ridges => {
                        if near_lava && patch > 0.57 {
                            surface = alt;
                            cap = 3;
                        }
                    }
                }
                if near_lava
                    && scatter > 0.60
                    && let Some(m) = c.shore
                {
                    surface = m;
                }
            }
            let lower = if i > 0 && underside != core {
                (lo + 2).min(hi)
            } else {
                lo
            };
            let upper = (hi - cap + 1).max(lower);
            column.push(lo, lower - 1, underside);
            column.push(lower, upper - 1, core);
            column.push(upper, hi, surface);
            if i == 0 {
                if basalt_pier && ceiling - hi < 155 && hi >= level {
                    column.push(hi + 1, ceiling - 1, Material::Basalt);
                } else {
                    let liquid = if vent(g, x, z, scale) {
                        ceiling - 1
                    } else {
                        level
                    };
                    column.push(hi + 1, liquid, Material::Lava);
                }
            }
            lining = underside;
        }
        let cap = if lining != Material::CavernRock {
            (roof_start + 2).min(top)
        } else {
            roof_start
        };
        column.push(roof_start, cap - 1, lining);
        column.push(cap, top - 1, Material::CavernRock);
        column.push(top, end - 1, Material::Bedrock);
        column
    }

    /// Reuse a profile sampled at this X/Z when decorating multiple floors.
    pub fn cavern_at(&self, at: Block, column: &CavernColumn) -> Sample<'a> {
        let y = at.0[1];
        let e = column.environment(y);
        let biome = self.select(at, e);
        let base = column.material(y);
        let mineral = base.and_then(|m| self.cavern_mineral(at, column, m, biome));
        Sample {
            at,
            environment: e,
            biome,
            material: mineral.map(|_| Material::Ore).or(base),
            mineral,
        }
    }

    pub(super) fn cavern(&self, at: Block) -> Sample<'a> {
        self.cavern_at(at, &self.cavern_column(at.0[0], at.0[2]))
    }
}
