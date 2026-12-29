use super::{Algorithm, Dimension, Environment, Habitat, Sample};
use crate::{coords::Block, terrain::Material};

impl<'a> Dimension<'a> {
    // A central massif and jittered outliers. All radii plus jitter stay
    // within half a cell, so adjacent island plans cannot cut each other off.
    pub(super) fn island(&self, x: i64, z: i64) -> Option<(i64, i64, i32)> {
        let axis = |v: i64| {
            let r = v.rem_euclid(768);
            (
                v.div_euclid(768) + i64::from(r >= 384),
                if r >= 384 { r - 768 } else { r },
            )
        };
        let (i, u) = axis(x);
        let (j, v) = axis(z);
        let g = &self.generator;
        let bits = g.draw(700, i, j);
        let core = i == 0 && j == 0;
        let jitter = |n: u64| if core { 0 } else { (n % 161) as i64 - 80 };
        let radius = if core {
            260.0
        } else {
            54.0 + (bits % 189) as f64
        };
        let distance = ((u - jitter(bits >> 12)) as f64).hypot((v - jitter(bits >> 28)) as f64);
        let edge = radius - distance + (g.field(701, x, z, 80) - 0.5) * 32.0;
        if edge < 0.0 {
            return None;
        }
        let plateau = (edge / radius * 1.9).min(1.0);
        let altitude = if core {
            120
        } else {
            75 + ((bits >> 44) % 180) as i64
        };
        let top = altitude + (48.0 * plateau + g.field(702, x, z, 60) * 6.0) as i64;
        let bottom = altitude - 4 - (edge * 0.42) as i64;
        let zone = if core {
            0
        } else if radius < 105.0 {
            250
        } else if edge < 18.0 {
            900
        } else if plateau >= 1.0 {
            500
        } else {
            700
        };
        Some((bottom, top, zone))
    }

    pub(super) fn sky(&self, at: Block) -> Sample<'a> {
        let [x, y, z] = at.0;
        let island = (self.kind.algorithm == Algorithm::Islands)
            .then(|| self.island(x, z))
            .flatten();
        let e = Environment {
            habitat: Habitat::Sky,
            temperature: 30,
            moisture: 0,
            elevation: y as i32,
            depth: 0,
            variation: island.map_or(0, |(_, _, v)| v),
        };
        let biome = if island.is_some() || self.kind.algorithm == Algorithm::Empty {
            self.select(at, e)
        } else {
            None
        };
        let material = island.and_then(|(bottom, top, _)| {
            if y == top {
                Some(biome.and_then(|b| b.surface).unwrap_or(Material::Starstone))
            } else if (bottom..top).contains(&y) {
                Some(Material::Starstone)
            } else {
                None
            }
        });
        Sample {
            at,
            environment: e,
            material,
            biome,
        }
    }
}
