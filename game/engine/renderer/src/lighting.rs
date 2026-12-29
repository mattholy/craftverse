//! Presentation-only shading. No world clock, simulation mutation or GPU dependency.
use craftverse_engine::{coords::Block, lighting::Lighting, mesh::Face, world::World};

#[derive(Clone, Copy)]
pub struct Shading {
    pub minute: u16,
    pub daylight_cycle: bool,
    pub ambient_occlusion: bool,
}

impl Shading {
    pub fn daylight(self) -> f32 {
        if !self.daylight_cycle {
            return 1.;
        }
        let phase = f32::from(self.minute % 1440) / 1440. * std::f32::consts::TAU;
        (0.42 - 0.65 * phase.cos()).clamp(0., 1.)
    }

    /// Corners in the order (--, +-, -+, ++), along Face::plane().
    pub fn corners(self, world: &World, block: Block, face: Face) -> [f32; 4] {
        if !self.ambient_occlusion {
            return [1.; 4];
        }
        let Some(outside) = face.neighbor(block) else {
            return [1.; 4];
        };
        let [a, b] = face.plane();
        let solid = |u: i64, v: i64| {
            let mut p = outside;
            let Some(x) = p.0[a].checked_add(u) else {
                return false;
            };
            let Some(y) = p.0[b].checked_add(v) else {
                return false;
            };
            p.0[a] = x;
            p.0[b] = y;
            matches!(world.get(p),Ok(Some(cell)) if cell.opaque)
        };
        std::array::from_fn(|i| {
            let u = if i & 1 == 0 { -1 } else { 1 };
            let v = if i & 2 == 0 { -1 } else { 1 };
            let x = solid(u, 0);
            let y = solid(0, v);
            let count = if x && y {
                3
            } else {
                x as usize + y as usize + solid(u, v) as usize
            };
            [1., 0.81, 0.63, 0.45][count]
        })
    }

    pub fn tint(self, lights: &Lighting, block: Block, face: Face, base: [f32; 3]) -> [f32; 3] {
        let light = face
            .neighbor(block)
            .and_then(|p| lights.get(p))
            .unwrap_or_default();
        let sky = f32::from(light.sky) / 15.;
        let lamp = (f32::from(light.local) / 15.).powi(3);
        let day = self.daylight();
        let normal = face.normal().map(|n| n as f32);
        let diffuse = 0.70 + normal[1] * 0.30 + normal[2] * 0.13 - normal[0] * 0.09;
        std::array::from_fn(|i| {
            let moon = [0.12, 0.18, 0.35][i];
            let ambient = sky * (moon + (1. - moon) * day) * diffuse;
            (base[i] * (0.055 + ambient) + [0.80, 0.41, 0.09][i] * lamp).min(1.)
        })
    }
}
