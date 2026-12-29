use super::Generator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaterBody {
    Ocean,
    Lake,
    River,
}

/// Coordinates in an archipelago, in unscaled metres. The outer margin
/// is open water on all four sides. No flood fill depends on loaded chunks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shore {
    Beach,
    Cliff,
}

pub(super) struct Coast {
    pub u: f64,
    pub v: f64,
    pub inland: f64,
    pub cliff: f64,
    pub island: bool,
}

impl Generator {
    pub(super) fn coast(&self, x: i64, z: i64) -> Coast {
        let scale = i64::from(self.scales.landform_percent);
        let width = 81920 * scale / 100;
        let axis = |value: i64| {
            let local = value.rem_euclid(width);
            let wrap = local >= width / 2;
            let index = value.div_euclid(width) + i64::from(wrap);
            let offset = local - i64::from(wrap) * width;
            (index, offset as f64 * 100.0 / scale as f64)
        };
        let (i, u) = axis(x);
        let (j, v) = axis(z);
        let bits = self.draw(401, i, j);
        let radius = 26600.0 + (bits % 4000) as f64;
        let aspect = 0.94 + ((bits >> 16) % 20) as f64 / 100.0;
        let warp = (self.field(402, x, z, 5200 * scale / 100) - 0.5) * 3800.0
            + (self.field(403, x, z, 800 * scale / 100) - 0.5) * 460.0;
        let inland = radius + warp - u.hypot(v * aspect);
        // A headland overlaps the continent even at the narrowest tide line.
        let headland =
            820.0 - (u - u.clamp(radius - 9400.0, radius + 3400.0)).hypot(v - 4800.0) + warp * 0.12;
        let island = 1450.0 + warp * 0.18 - (u - 35200.0).hypot((v - 9600.0) * 1.3);
        let inland = inland.max(headland).max(island);
        let cliff = ((self.field(404, x, z, 1600 * scale / 100) - 0.46) * 8.0).clamp(0.0, 1.0);
        Coast {
            u,
            v,
            inland,
            cliff,
            island: island >= 0.0,
        }
    }
}

impl Coast {
    pub fn shore(&self) -> Option<Shore> {
        (0.0..70.0)
            .contains(&self.inland)
            .then_some(if self.cliff > 0.5 {
                Shore::Cliff
            } else {
                Shore::Beach
            })
    }

    pub fn grade(&self, raw: f64) -> i64 {
        // An enclosed salt flat can lie below sea level without an ocean connection.
        let depression = (1.0 - (self.u + 10240.0).hypot(self.v) / 760.0).max(0.0);
        let grade = raw * (1.0 - depression) - 28.0 * depression;
        let t = (self.inland / 800.0).min(1.0);
        let face = (self.inland / 16.0).min(1.0) * 44.0 * self.cliff;
        (grade * t + face * (1.0 - t)).round() as i64
    }
}
