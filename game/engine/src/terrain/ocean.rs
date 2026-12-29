use super::Generator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaterBody {
    Ocean,
    Lake,
    River,
}

/// Coordinates in an archipelago, in unscaled metres. The outer margin
/// is open water on all four sides. No flood fill depends on loaded chunks.
pub(super) struct Coast {
    pub u: f64,
    pub v: f64,
    pub inland: f64,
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
        Coast { u, v, inland }
    }
}

impl Coast {
    pub fn grade(&self, raw: f64) -> i64 {
        // An enclosed salt flat can lie below sea level without an ocean connection.
        let depression = (1.0 - (self.u + 10240.0).hypot(self.v) / 760.0).max(0.0);
        let grade = raw * (1.0 - depression) - 28.0 * depression;
        (grade * (self.inland / 800.0).clamp(0.0, 1.0)).round() as i64
    }
}
