use super::Generator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaterBody {
    Ocean,
    Lake,
    River,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shore {
    Beach,
    Cliff,
}

/// Coordinates in an archipelago, in unscaled metres. The outer margin
/// is open water on all four sides. No flood fill depends on loaded chunks.
#[derive(Clone, Copy)]
pub(super) struct Coast {
    pub to_mouth: f64,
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
        // Flatten the estuary fan towards its common shoreline. Its headwaters
        // run between two ranges, leaving closed catchments intact.
        let fan = ((2500.0 - (v + 10240.0).abs()) / 2000.0).clamp(0.0, 1.0)
            * ((u - 15000.0) / 3000.0).clamp(0.0, 1.0);
        let to_mouth = radius - 1600.0 - u;
        let inland = (inland * (1.0 - fan) + to_mouth * fan)
            .max(headland)
            .max(island);
        let cliff = ((self.field(404, x, z, 1600 * scale / 100) - 0.46) * 8.0).clamp(0.0, 1.0);
        Coast {
            u,
            v,
            inland,
            to_mouth,
            cliff: cliff * (1.0 - fan),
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

    pub fn grade(&self, raw: f64) -> f64 {
        // An enclosed salt flat can lie below sea level without an ocean connection.
        let depression = (1.0 - (self.u + 10240.0).hypot(self.v) / 760.0).max(0.0);
        let grade = raw * (1.0 - depression) - 28.0 * depression;
        let t = (self.inland / 800.0).min(1.0);
        let face = (self.inland / 16.0).min(1.0) * 44.0 * self.cliff;
        grade * t + face * (1.0 - t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Seabed {
    Shelf,
    Slope,
    Ridge,
    Basin,
    Trench,
}

impl Generator {
    pub(super) fn seabed(&self, x: i64, z: i64, d: f64) -> (i64, Seabed) {
        use Seabed::*;
        if d < 900.0 {
            return (-(d / 10.0).ceil().max(2.0) as i64, Shelf);
        }
        // A shared oceanic field takes over completely before any tile edge.
        let scale = i64::from(self.scales.landform_percent);
        let plate = self.field(405, x, z, 2400 * scale / 100);
        let ridge = (1.0 - (plate - 0.34).abs() / 0.13).max(0.0);
        let trench = (1.0 - (plate - 0.76).abs() / 0.09).max(0.0);
        let rough = self.field(406, x, z, 440 * scale / 100);
        let floor = 590.0 + 80.0 * rough - 375.0 * ridge + 305.0 * trench;
        let t = ((d - 900.0) / 1800.0).min(1.0);
        let depth = 90.0 + (floor - 90.0) * t * t * (3.0 - 2.0 * t);
        let kind = if t < 1.0 {
            Slope
        } else if ridge > 0.45 {
            Ridge
        } else if trench > 0.45 {
            Trench
        } else {
            Basin
        };
        (-(depth.round() as i64), kind)
    }
}
