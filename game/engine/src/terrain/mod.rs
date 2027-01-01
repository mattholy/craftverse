//! Sample world-space columns independently of chunk scheduling.
use crate::{
    coords::{Block, Local, SIDE, Section},
    random::WorldSeed,
    world::{SectionData, Voxel},
};

pub mod dimensions;
mod ocean;
pub use ocean::{Seabed, Shore, WaterBody};
pub const SEA_LEVEL: i64 = 0;
mod atmosphere;
mod climate;
mod drainage;
mod memo;
pub use drainage::{Channel, Outlet};
mod relief;
mod wild;
pub use relief::RangePlan;
mod version;
pub use version::RestoreError;
mod structures;
pub use structures::Ruin;
mod geology;
pub use climate::{Biome, Climate, Marine, WaterZone, Wind};
pub use geology::OreBand;
pub const VERSION: u32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum Material {
    Rock,
    Snow,
    Water,
    Gravel,
    Silt,
    Masonry,
    Ore,
    Soil,
    Grass,
    Sand,
    Humus,
    PaleSoil,
    Ice,
    Podzol,
    Salt,
    RedStone,
    Clay,
    DrySoil,
    Loam,
    Mycelium,
    Sulfur,
    DarkStone,
    Crystal,
    Moss,
    Calcite,
    Lava,
    Basalt,
    EmberSoil,
    Ash,
    SoulClay,
    BlueSoil,
    Starstone,
    Pumice,
    CloudSoil,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    pub floodplain: bool,
    pub marine: Option<Marine>,
    pub water: Option<i64>,
    pub seabed: Option<Seabed>,
    pub shore: Option<Shore>,
    pub island: bool,
    pub body: Option<WaterBody>,
    pub climate: Climate,
    pub height: i64,
    pub surface: Material,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scales {
    pub biome_m: u16,
    pub landform_percent: u16,
    pub detail_m: u16,
}

impl Default for Scales {
    fn default() -> Self {
        Self {
            biome_m: 720,
            landform_percent: 100,
            detail_m: 96,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Highlands {
    pub start: u16,
    pub percent: u16,
    pub ceiling: u16,
}

impl Highlands {
    fn valid(self) -> bool {
        self.start < self.ceiling && (100..=300).contains(&self.percent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generator {
    scales: Scales,
    seed: u64,
    ore: OreBand,
    wind: Wind,
    foothills: u8,
    wild: bool,
    highlands: Option<Highlands>,
}

impl Generator {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            scales: Scales::default(),
            ore: OreBand::default(),
            wind: Wind::West,
            foothills: 0,
            wild: false,
            highlands: None,
        }
    }

    pub fn with_highlands(mut self, highlands: Option<Highlands>) -> Option<Self> {
        self.highlands = highlands;
        highlands.is_none_or(Highlands::valid).then_some(self)
    }
    pub fn with_wild(mut self, enabled: bool) -> Self {
        self.wild = enabled;
        self
    }
    pub fn with_scales(mut self, scales: Scales) -> Option<Self> {
        if !(128..=8192).contains(&scales.biome_m)
            || !(100..=300).contains(&scales.landform_percent)
            || !(48..=512).contains(&scales.detail_m)
        {
            return None;
        }
        self.scales = scales;
        Some(self)
    }

    /// Amplitude of the folded field, independent of where a player starts.
    pub fn with_foothills(mut self, height: u8) -> Option<Self> {
        if height > 64 {
            return None;
        }
        self.foothills = height;
        Some(self)
    }

    pub fn draw(&self, domain: u64, x: i64, z: i64) -> u64 {
        // Keep field streams stable when only the terrain recipe changes.
        const STREAM_VERSION: u32 = 1;
        WorldSeed(self.seed ^ domain)
            .terrain(STREAM_VERSION, [x, z])
            .next_u64()
    }

    /// A continuous density mask for package-defined groups of landmarks.
    pub fn patch_density(&self, domain: u64, x: i64, z: i64, scale: u16) -> f64 {
        ((self.field(domain, x, z, i64::from(scale.max(1))) - 0.31) * 2.1).clamp(0., 1.)
    }

    /// Smooth value noise. Only bounded offsets enter floating-point arithmetic.
    fn field(&self, domain: u64, x: i64, z: i64, span: i64) -> f64 {
        self.shifted_field(domain, x, z, span, [0.; 2])
    }

    fn shifted_field(&self, domain: u64, x: i64, z: i64, span: i64, shift: [f64; 2]) -> f64 {
        let axis = |v: i64, offset: f64| {
            let t = (v.rem_euclid(span) as f64 + offset) / span as f64;
            let f = t - t.floor();
            (
                v.div_euclid(span) + t.floor() as i64,
                f * f * (3.0 - 2.0 * f),
            )
        };
        let (i, u) = axis(x, shift[0]);
        let (j, v) = axis(z, shift[1]);
        let node = |a, b| (self.draw(domain, a, b) >> 32) as f64 / u32::MAX as f64;
        let row = |b| node(i, b) * (1.0 - u) + node(i + 1, b) * u;
        row(j) * (1.0 - v) + row(j + 1) * v
    }

    /// Use the same landing search for sessions and surveys. Skip exposed cliff edges.
    pub fn land_start(&self) -> (i64, i64) {
        (0..128)
            .map(|i| ((i % 16 - 8) * 256 + 8, (i / 16 - 4) * 256 + 8))
            .find(|&(x, z)| {
                let c = self.column(x, z);
                c.water.is_none()
                    && (!self.wild
                        || [(2, 0), (-2, 0), (0, 2), (0, -2)].iter().all(|(a, b)| {
                            let next = self.column(x + a, z + b);
                            next.water.is_none() && next.height.abs_diff(c.height) <= 2
                        }))
            })
            .unwrap_or((8, 8))
    }

    // Slope probes need the same river and coast shaping as full columns,
    // but never evaluate the local climate, biome rules or another slope probe.
    fn land_height(&self, x: i64, z: i64, coast: &ocean::Coast) -> (f64, Option<drainage::Bank>) {
        let bank = coast.estuary().or_else(|| {
            if self.wild {
                self.watershed(x, z)
            } else {
                self.region(x, z).map(|plan| plan.bank(x, z))
            }
        });
        let raw = self.relief(x, z, self.hills(x, z));
        let raw = if self.wild {
            self.escarpments(x, z, raw)
        } else {
            raw
        };
        let height = match bank {
            Some(b) if b.distance <= 0.0 => b.bed as f64,
            Some(b) if self.wild && b.distance < 600. => b.valley_height(
                coast.grade(raw),
                self.field(1304, x, z, 92),
                self.field(1305, x, z, 26),
            ),
            Some(b) if b.distance < 600.0 => b.shape(coast.grade(raw), self.field(303, x, z, 72)),
            _ => coast.grade(raw),
        };
        // Apply after river grading so the bank and its terraces share one profile.
        let height = if let Some(h) = self.highlands {
            let gain = f64::from(h.percent - 100) / 100.;
            (height + (height - f64::from(h.start)).max(0.) * gain).min(f64::from(h.ceiling))
        } else {
            height
        };
        (height, bank)
    }

    fn ground_height(&self, x: i64, z: i64) -> f64 {
        self.topography(x, z).0
    }

    fn topography(&self, x: i64, z: i64) -> (f64, Option<drainage::Bank>, ocean::Coast) {
        thread_local! {static GROUND:memo::Grid<(f64,Option<drainage::Bank>,ocean::Coast)>=memo::Grid::new(4096);}
        GROUND.with(|grid| {
            grid.get(self, x, z, || {
                let coast = self.shoreline(x, z);
                if coast.inland < 0. {
                    (SEA_LEVEL as f64, None, coast)
                } else {
                    let (height, bank) = self.land_height(x, z, &coast);
                    (height, bank, coast)
                }
            })
        })
    }

    pub fn column(&self, x: i64, z: i64) -> Column {
        thread_local! {static COLUMNS:memo::Grid<Column>=memo::Grid::new(2048);}
        COLUMNS.with(|grid| grid.get(self, x, z, || self.sample_column(x, z)))
    }

    fn sample_column(&self, x: i64, z: i64) -> Column {
        let (raw, bank, coast) = self.topography(x, z);
        if coast.inland < 0.0 {
            let (height, seabed) = self.seabed(x, z, -coast.inland);
            return Column {
                floodplain: false,
                height,
                marine: Some(self.marine(x, z, -height)),
                seabed: Some(seabed),
                water: Some(SEA_LEVEL),
                body: Some(WaterBody::Ocean),
                shore: None,
                island: false,
                climate: self.climate(x, z, SEA_LEVEL, 0.0, coast.inland),
                surface: Material::Gravel,
            };
        }

        // Quantize only after the slope sampler has access to continuous heights.
        let height = raw.round() as i64;
        let bed = bank.filter(|b| b.distance <= 0.0).map(|b| b.bed);
        let bar = self.wild
            && bed.is_none()
            && bank.is_some_and(|b| {
                b.distance < 13.
                    && b.distance
                        < 16. * (self.field(1306, x, z, 51) - 0.37)
                            + 4. * (self.field(1307, x, z, 9) - 0.5)
            });
        let floodplain = !bar && bed.is_none() && bank.is_some_and(|b| b.distance <= b.plain);
        let shore = if bar {
            Some(Shore::Beach)
        } else {
            coast
                .shore()
                .filter(|_| !bank.is_some_and(|b| b.distance <= b.plain))
        };
        let climate = self.climate(
            x,
            z,
            height,
            bank.map_or(f64::INFINITY, |b| b.distance),
            coast.inland,
        );
        Column {
            floodplain,
            seabed: None,
            marine: None,
            shore,
            island: coast.island,
            body: bank.filter(|b| b.distance <= 0.0).map(|b| {
                if b.lake {
                    WaterBody::Lake
                } else {
                    WaterBody::River
                }
            }),
            water: bed.map(|y| y + 2),
            climate,
            height,
            surface: if bed.is_some() {
                Material::Gravel
            } else if floodplain {
                Material::Silt
            } else {
                match shore {
                    Some(Shore::Beach) => Material::Sand,
                    Some(Shore::Cliff) => Material::Rock,
                    None => climate.cover(),
                }
            },
        }
    }

    pub fn layer(&self, column: Column, block: Block) -> Option<Material> {
        let y = block.0[1];
        if y > column.height {
            column
                .water
                .filter(|&top| y <= top)
                .map(|_| Material::Water)
        } else if self.wild
            && y < column.height
            && let Some(m) = self.karst(column, block)
        {
            m
        } else if y == column.height {
            Some(column.surface)
        } else if y >= column.height - 3 {
            Some(Material::Soil)
        } else {
            if y <= column.height - 8 {
                return self.underground(block);
            }
            Some(Material::Rock)
        }
    }

    pub fn material(&self, block: Block) -> Option<Material> {
        let [x, _, z] = block.0;
        self.layer(self.column(x, z), block)
    }

    /// The host maps logical materials into its own registry palette.
    pub fn section(
        &self,
        section: Section,
        map: impl Fn(Material) -> Voxel,
    ) -> Option<SectionData> {
        let [x0, y0, z0] = section.block(Local::new([0; 3])?)?.0;
        let mut data = SectionData::default();
        for dz in 0..SIDE {
            for dx in 0..SIDE {
                let (x, z) = (x0 + dx, z0 + dz);
                let column = self.column(x, z);
                for dy in 0..SIDE {
                    let at = Block([x, y0 + dy, z]);
                    if let Some(m) = self.layer(column, at) {
                        data.set(Local::new([dx as u8, dy as u8, dz as u8])?, Some(map(m)));
                    }
                }
            }
        }
        Some(data)
    }
}
