use super::{Generator, Material};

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
        let gradient = (self.relief(x.saturating_add(192), z, 0.)
            - self.relief(x.saturating_sub(192), z, 0.))
            / 384.0;
        let wind = match self.wind {
            Wind::West => 1.0,
            Wind::East => -1.0,
        };
        let exposure = (gradient * wind * 1.8).clamp(-1.0, 1.0);
        let size = i64::from(self.scales.biome_m);
        // Smaller catchments nest within each broad temperature region.
        let basin = if self.wild { size * 2 / 9 } else { size };
        let mut humidity = 1000.0 * self.field(4, x, z, basin);
        // The windward influence of a sheltered inland sea is much shorter.
        let fetch = if self.wild && self.coast(x, z).inland > inland {
            360.
        } else {
            2400.
        };
        if inland < fetch {
            let left = self.coast(x.saturating_sub(192), z).inland;
            let right = self.coast(x.saturating_add(192), z).inland;
            let onshore = ((right - left) * wind / 384.0).clamp(-1.0, 1.0);
            let reach = 1.0 - inland.max(0.0) / fetch;
            humidity += reach * (100.0 + 200.0 * onshore);
            air += (self.water_temp(x, z) - air) * reach * (0.35 + 0.25 * onshore);
        }
        let temperature = air.round() as i32;
        let riparian = (160.0 - water_distance.max(0.0)).max(0.0);
        let moisture = (humidity + exposure * 320.0 + riparian)
            .round()
            .clamp(0.0, 1000.0) as i32;
        let tree_line = 820 + (sea_temp * 1.5) as i64 + i64::from(moisture) / 6;
        let snow_line = 1270 + (sea_temp * 1.1) as i64 - i64::from(moisture) / 5;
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
