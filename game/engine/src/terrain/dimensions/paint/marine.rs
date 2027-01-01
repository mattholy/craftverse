//! Seabed variation and water-column growth, evaluated in absolute coordinates.
use super::*;
use crate::terrain::Generator;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Patch {
    salt: u32,
    depth: [u16; 2],
    temperature: [i32; 2],
    scale: u16,
    threshold: u8,
    bed: StableId,
    growth: Option<Growth>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Growth {
    density: u8,
    height: [u8; 2],
    species: Vec<[StableId; 2]>,
}

impl Patch {
    pub(super) fn blocks(&self) -> impl Iterator<Item = &StableId> {
        std::iter::once(&self.bed)
            .chain(self.growth.iter().flat_map(|g| g.species.iter().flatten()))
    }

    fn key(&self) -> u64 {
        0xC200_0000_0000_0000 | (u64::from(self.salt) << 8)
    }
}

impl Paint {
    pub(super) fn valid_marine(&self, habitat: Habitat) -> bool {
        if self.marine.is_empty() {
            return true;
        }
        let mut salts = BTreeSet::new();
        habitat == Habitat::Seafloor
            && self.marine.len() <= 12
            && self.marine.iter().all(|p| {
                salts.insert(p.salt)
                    && p.depth[0] >= 1
                    && p.depth[0] <= p.depth[1]
                    && p.temperature[0] <= p.temperature[1]
                    && (1..=512).contains(&p.scale)
                    && p.threshold <= 100
                    && p.growth.as_ref().is_none_or(|g| {
                        g.density <= 100
                            && g.height[0] >= 1
                            && g.height[0] <= g.height[1]
                            && g.height[1] <= 32
                            && (1..=8).contains(&g.species.len())
                    })
            })
    }

    fn patch(&self, g: &Generator, x: i64, z: i64, depth: i64, temp: i32) -> Option<&Patch> {
        self.marine.iter().find(|p| {
            (i64::from(p.depth[0])..=i64::from(p.depth[1])).contains(&depth)
                && (p.temperature[0]..=p.temperature[1]).contains(&temp)
                && (p.threshold == 0
                    || 100. * g.patch_density(p.key(), x, z, p.scale) >= f64::from(p.threshold))
        })
    }

    /// Temperature is measured at the water surface in tenths of a degree Celsius.
    pub fn marine_top(
        &self,
        g: &Generator,
        x: i64,
        z: i64,
        depth: i64,
        temperature: i32,
    ) -> Option<&StableId> {
        Some(&self.patch(g, x, z, depth, temperature)?.bed)
    }

    /// Returns stem, tip and total height. The top water/ice cell is never replaced.
    pub fn marine_growth(
        &self,
        g: &Generator,
        x: i64,
        z: i64,
        depth: i64,
        temperature: i32,
    ) -> Option<(&StableId, &StableId, i64)> {
        if depth < 2 {
            return None;
        }
        let patch = self.patch(g, x, z, depth, temperature)?;
        let growth = patch.growth.as_ref()?;
        let domain = patch.key();
        let bits = g.draw(domain + 1, x, z);
        if bits % 100 >= u64::from(growth.density) {
            return None;
        }
        // Several distinct colonies per shoal. Correlated heights form outcrops,
        // while individual shoots vary even when their roots share a colony.
        let size = growth.species.len();
        let index = if size == 1 {
            0
        } else {
            let hue = g.field(domain + 2, x, z, 5);
            ((hue * size as f64) as usize).min(size - 1)
        };
        let [stem, tip] = &growth.species[index];
        let [min, max] = growth.height.map(i64::from);
        let height = if min == max {
            min
        } else {
            let jitter = (bits >> 48) as f64 / 65536.;
            let rise = 0.62 * g.patch_density(domain + 3, x, z, 4) + 0.38 * jitter;
            min + (rise * (max - min + 1) as f64) as i64
        };
        Some((stem, tip, height.min(depth - 1)))
    }
}
