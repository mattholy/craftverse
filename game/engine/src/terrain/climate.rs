use super::{Generator, Material};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Biome {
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
}

impl Climate {
    pub(super) fn cover(self) -> Material {
        match self.biome {
            Biome::Steppe => Material::Sand,
            Biome::Forest => Material::Humus,
            Biome::Meadow | Biome::Transition => Material::Grass,
        }
    }
}

impl Generator {
    pub(super) fn climate(&self, x: i64, z: i64) -> Climate {
        let temperature = (40.0 + 240.0 * self.field(3, x, z, 960)).round() as i32;
        let moisture = (1000.0 * self.field(4, x, z, 720)).round() as i32;
        let biome = match moisture - (temperature - 150) / 2 {
            ..=300 => Biome::Steppe,
            301..=380 | 601..=680 => Biome::Transition,
            381..=600 => Biome::Meadow,
            _ => Biome::Forest,
        };
        Climate {
            temperature,
            moisture,
            biome,
        }
    }
}
