//! The same vertical runs feed point samples, sparse sections and the playable
//! world. Work per column depends on the number of vaults, not the world height.
use super::{Dimension, Environment, Habitat, Sample};
use crate::{
    coords::Block,
    terrain::{Generator, Material, region::ramp},
};
use serde::{Deserialize, Serialize};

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
    // At most two runs per ledge and two for its supporting floor. The two
    // seals, a roof and a single uninterrupted liquid run complete the profile.
    runs: [(i64, i64, Material); 2 * MAX_TIERS + 6],
    len: usize,
}

impl CavernColumn {
    /// Inclusive, ordered, non-overlapping solid and liquid intervals.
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

    fn environment(&self, y: i64) -> Environment {
        Environment {
            habitat: Habitat::Cavern,
            temperature: 650 + self.variation / 3,
            moisture: 0,
            elevation: y as i32,
            depth: 0,
            variation: self.variation,
        }
    }
}

// Each potential source belongs to a world-space cell. Keep its entire mouth
// inside the cell so a fall can cross a chunk seam without consulting a neighbour.
fn vent(g: &Generator, x: i64, z: i64, scale: i64) -> bool {
    let width = (scale / 3).max(32);
    let bits = g.draw(620, x.div_euclid(width), z.div_euclid(width));
    if !bits.is_multiple_of(3) {
        return false;
    }
    let radius = 1 + ((bits >> 8) % 3) as i64;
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
        let mut column = CavernColumn {
            floor: level,
            variation,
            runs: [(0, 0, Material::CavernRock); 2 * MAX_TIERS + 6],
            len: 0,
        };
        let crust = u64::from(v.crust);
        let bottom = min + 1 + (g.draw(608, x, z) % crust) as i64;
        let top = end - 1 - (g.draw(609, x, z) % crust) as i64;
        let pitch = height as f64 / (f64::from(v.tiers) + 1.);
        let spine = noise(601, scale / 2);
        let crag = ramp((spine - 0.62) * 5.);
        let detail = g.field(610, x, z, (scale / 18).max(6)) - 0.5;
        let coast = noise(602, scale) - 0.47 + 0.42 * (noise(611, scale / 3) - 0.5);
        // Wide, gently sloping beaches give way to broken inland scarps.
        let plain = if coast < 0. {
            coast * (level - min) as f64
        } else {
            (0.55 * coast + 0.25 * ramp((coast - 0.105) * 16.)) * pitch
        };
        let basalt = ramp((0.24 - variation as f64 / 1000.) * 12.);
        let spire = ramp((noise(612, (scale / 14).max(8)) - 0.43) * 4.);
        let relief = plain + pitch * (0.36 * crag + 0.35 * basalt * spire + 0.035 * detail);
        let bed = (level + relief.round() as i64).max(bottom + 1);

        // Roof and ledges share a broad fold, with independent smaller lobes.
        // Dense spines reach through adjacent bands while eroded bands vanish.
        let bend = noise(613, scale) - 0.5;
        let teeth = ramp((noise(614, scale / 4) - 0.53) * 3.);
        let roof = end
            - i64::from(v.crust)
            - 1
            - (pitch * (0.12 + 0.35 * noise(603, scale) + 0.35 * teeth + detail * 0.09)) as i64;
        let mut bands = [(bottom, bed); MAX_TIERS + 1];
        let mut n = 1;
        for tier in 0..v.tiers {
            let k = 630 + u64::from(tier) * 4;
            let branch = noise(k, scale / 2);
            let fine = noise(k + 1, scale / 6) - 0.5;
            let density = branch + 0.29 * fine + 0.16 * (spine - 0.5) + detail * 0.07 - 0.43;
            if density <= 0. {
                continue;
            }
            let dip = noise(k + 2, scale) - 0.5;
            let axis = f64::from(tier) + 0.93 + 0.43 * bend + 0.48 * dip + 0.15 * fine;
            let width = density.sqrt();
            let root = crag * ramp(density * 4.);
            let foot = axis - width * (0.29 + 0.28 * branch) - 0.65 * root;
            let crown = axis + width * (0.18 + 0.15 * fine) + 0.28 * root;
            let lo = level + (pitch * foot).round() as i64;
            let hi = level + (pitch * crown).round() as i64;
            // If the buttress reaches the sea, anchor it in the seabed.
            // Cutting it horizontally at the waterline would leave a flat slit.
            bands[n] = (if lo <= level { bottom } else { lo }, hi);
            n += 1;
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
        for (i, &(lo, hi)) in bands[..=last].iter().enumerate() {
            let at = Block([x, hi, z]);
            let surface = self
                .select(at, column.environment(hi))
                .and_then(|b| b.surface)
                .unwrap_or(Material::CavernRock);
            let rock = if surface == Material::Basalt {
                Material::Basalt
            } else {
                Material::CavernRock
            };
            column.push(lo, hi - 1, rock);
            column.push(hi, hi, surface);
            if i == 0 {
                let ceiling = if last == 0 { roof_start } else { bands[1].0 };
                let liquid = if vent(g, x, z, scale) {
                    ceiling - 1
                } else {
                    level
                };
                column.push(hi + 1, liquid, Material::Lava);
            }
        }
        column.push(roof_start, top - 1, Material::CavernRock);
        column.push(top, end - 1, Material::Bedrock);
        column
    }

    pub(super) fn cavern_at(&self, at: Block, column: &CavernColumn) -> Sample<'a> {
        let y = at.0[1];
        let e = column.environment(y);
        Sample {
            at,
            environment: e,
            biome: self.select(at, e),
            material: column.material(y),
        }
    }

    pub(super) fn cavern(&self, at: Block) -> Sample<'a> {
        self.cavern_at(at, &self.cavern_column(at.0[0], at.0[2]))
    }
}
