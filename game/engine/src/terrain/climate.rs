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

    pub(super) fn climate(&self, x: i64, z: i64, height: i64, water_distance: f64) -> Climate {
        let sea_temp = 80.0 + 125.0 * self.field(3, x, z, i64::from(self.scales.biome_m) * 4 / 3);
        let temperature = (sea_temp - 0.065 * height as f64).round() as i32;
        let gradient =
            (self.relief(x.saturating_add(192), z) - self.relief(x.saturating_sub(192), z)) / 384.0;
        let wind = match self.wind {
            Wind::West => 1.0,
            Wind::East => -1.0,
        };
        let exposure = (gradient * wind * 1.8).clamp(-1.0, 1.0);
        let humidity = 1000.0 * self.field(4, x, z, i64::from(self.scales.biome_m));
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
