use super::{Generator, Material, region::ramp};

// Tenths of a degree per vertical metre in the stretched overworld.
const LAPSE: f64 = 0.075;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Biome {
    Alpine,
    Snowfield,
    Steppe,
    Meadow,
    Forest,
    Transition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Climate {
    /// Tenths of a degree Celsius.
    pub temperature: i32,
    /// Relative moisture index, 0..=1000.
    pub moisture: i32,
    pub biome: Biome,
    pub tree_line: i64,
    pub snow_line: i64,
}

impl Climate {
    pub(super) fn cover(self) -> Material {
        match self.biome {
            Biome::Snowfield => Material::Snow,
            Biome::Alpine => Material::Rock,
            Biome::Steppe => Material::Sand,
            Biome::Forest => Material::Humus,
            Biome::Meadow | Biome::Transition => Material::Grass,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Wind {
    West,
    East,
}

impl Generator {
    pub fn with_wind(mut self, wind: Wind) -> Self {
        self.wind = wind;
        self
    }

    pub(super) fn climate(
        &self,
        x: i64,
        z: i64,
        height: i64,
        water_distance: f64,
        inland: f64,
    ) -> Climate {
        let sea_temp = 80.0 + 125.0 * self.field(3, x, z, i64::from(self.scales.biome_m) * 4 / 3);
        let mut air = sea_temp - 0.065 * height as f64;
        let size = i64::from(self.scales.biome_m);
        let (exposure, humidity, local_temp) = if self.wild {
            let flow = self.circulation(x, z);
            let [u, v] = flow.wind;
            let marine = flow.marine;
            let onshore = (1. - inland.max(0.) / 800.).max(0.);
            let reach = (0.42 * marine + 0.25 * onshore).min(0.67);
            // Include the continental air mass before solving the tree and snow
            // lines. Previously only the biome router saw this ±16 °C term.
            let regional = (self.field(502, x, z, size * 3) - 0.5) * 320.;
            let mut local = sea_temp + (self.water_temp(x, z) - sea_temp) * reach + regional;
            // Dry heat fades across banks and foothills instead of switching
            // by habitat or abruptly disappearing at a particular elevation.
            let dry = ramp((self.aridity(x, z) - 0.54) / 0.23)
                * ramp((580. - height as f64) / 360.)
                * ramp(water_distance / 245.)
                * ramp(inland / 215.);
            local += 116. * dry;
            // Tilt and aspect of the local slope, independent of stream order.
            let dx = self.ground_height(x.saturating_add(4), z)
                - self.ground_height(x.saturating_sub(4), z);
            let dz = self.ground_height(x, z.saturating_add(4))
                - self.ground_height(x, z.saturating_sub(4));
            let exposure = ((dx * u + dz * v) / (8. * u.hypot(v).max(0.1))).clamp(-1., 1.);
            local += 12. * (dz / 8.).clamp(-1., 1.) + flow.lee * 24.;
            air = local - LAPSE * height as f64;
            // Regional water supply dominates the smaller exposure patches.
            let humidity = 580. * self.field(4, x, z, size)
                + 220. * self.field(4, x, z, size * 2 / 9)
                - 365. * dry
                + 490. * (flow.moisture - 0.32)
                + 440. * flow.rain
                - 245. * flow.lee
                + 80. * onshore;
            (exposure * 0.36, humidity, local)
        } else {
            let gradient = (self.relief(x.saturating_add(192), z, 0., inland)
                - self.relief(x.saturating_sub(192), z, 0., inland))
                / 384.0;
            let wind = match self.wind {
                Wind::West => 1.0,
                Wind::East => -1.0,
            };
            let exposure = (gradient * wind * 1.8).clamp(-1.0, 1.0);

            let mut humidity = 1000.0 * self.field(4, x, z, size);
            let fetch = 2400.;
            if inland < fetch {
                let left = self.coast(x.saturating_sub(192), z).inland;
                let right = self.coast(x.saturating_add(192), z).inland;
                let onshore = ((right - left) * wind / 384.0).clamp(-1.0, 1.0);
                let reach = 1.0 - inland.max(0.0) / fetch;
                humidity += reach * (100.0 + 200.0 * onshore);
                air += (self.water_temp(x, z) - air) * reach * (0.35 + 0.25 * onshore);
            }
            (exposure, humidity, sea_temp)
        };
        let temperature = air.round() as i32;
        let riparian = (160.0 - water_distance.max(0.0)).max(0.0);
        let moisture = (humidity + exposure * 320.0 + riparian)
            .round()
            .clamp(0.0, 1000.0) as i32;
        let tree_line = if self.wild {
            (((local_temp - 48.) / LAPSE) as i64 + 130 + i64::from(moisture) / 6).max(240)
        } else {
            820 + (sea_temp * 1.5) as i64 + i64::from(moisture) / 6
        };
        let snow_line = if self.wild {
            // Above freezing, even a wet windward slope cannot support a
            // permanent ice cap. Cold plains remain possible below treeline.
            ((local_temp / LAPSE).ceil() as i64 + 235 - i64::from(moisture) / 6)
                .max(tree_line + 170)
        } else {
            1270 + (sea_temp * 1.1) as i64 - i64::from(moisture) / 5
        };
        let biome = if height >= snow_line {
            Biome::Snowfield
        } else if height >= tree_line {
            Biome::Alpine
        } else {
            match moisture - (temperature - 150) / 2 {
                ..=300 => Biome::Steppe,
                301..=380 | 601..=680 => Biome::Transition,
                381..=600 => Biome::Meadow,
                _ => Biome::Forest,
            }
        };
        Climate {
            temperature,
            moisture,
            biome,
            tree_line,
            snow_line,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WaterZone {
    Frozen,
    Cold,
    Temperate,
    Mild,
    Warm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marine {
    pub zone: WaterZone,
    pub deep: bool,
    /// Tenths of a degree Celsius.
    pub surface: i32,
    pub bottom: i32,
}

impl Generator {
    fn water_temp(&self, x: i64, z: i64) -> f64 {
        self.field(410, x, z, i64::from(self.scales.biome_m) * 4) * 380.0 - 50.0
    }
    pub(super) fn marine(&self, x: i64, z: i64, depth: i64) -> Marine {
        let surface = (self.water_temp(x, z).round() as i32).max(-18);
        let zone = match surface {
            ..=0 => WaterZone::Frozen,
            1..=80 => WaterZone::Cold,
            81..=160 => WaterZone::Temperate,
            161..=230 => WaterZone::Mild,
            _ => WaterZone::Warm,
        };
        let bottom = surface + (30 - surface) * (depth.min(800) as i32) / 800;
        Marine {
            zone,
            deep: depth >= 200,
            surface,
            bottom,
        }
    }
}
