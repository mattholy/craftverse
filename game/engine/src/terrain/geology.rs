use super::{Generator, Material};
use crate::coords::Block;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OreBand {
    pub min_y: i64,
    pub max_y: i64,
    pub per_thousand: u16,
}

impl Default for OreBand {
    fn default() -> Self {
        Self {
            min_y: -384,
            max_y: -32,
            per_thousand: 24,
        }
    }
}

impl Generator {
    pub fn with_ore(mut self, band: OreBand) -> Option<Self> {
        if band.min_y > band.max_y || band.per_thousand > 1000 {
            return None;
        }
        self.ore = band;
        Some(self)
    }

    pub(super) fn volume(&self, domain: u64, [x, y, z]: [i64; 3]) -> f64 {
        let level = y.div_euclid(24);
        let f = y.rem_euclid(24) as f64 / 24.0;
        let mix = f * f * (3.0 - 2.0 * f);
        let slice = |n: i64| {
            self.field(
                domain ^ (n as u64).wrapping_mul(0x9e3779b97f4a7c15),
                x,
                z,
                40,
            )
        };
        slice(level) * (1.0 - mix) + slice(level + 1) * mix
    }

    pub(super) fn underground(&self, block: Block) -> Option<Material> {
        let [x, y, z] = block.0;
        if (self.volume(101, block.0) - 0.5).abs() < 0.09
            && (self.volume(102, block.0) - 0.5).abs() < 0.13
        {
            return None;
        }
        let ore = self.ore;
        let draw = self.draw(103 ^ (y as u64).rotate_left(32), x, z);
        if (ore.min_y..=ore.max_y).contains(&y) && draw % 1000 < u64::from(ore.per_thousand) {
            Some(Material::Ore)
        } else {
            Some(Material::Rock)
        }
    }
}
