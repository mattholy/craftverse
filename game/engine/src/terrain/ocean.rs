use super::{Generator, region::ramp};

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
    rim: Option<f64>,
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
        // Flatten the estuary fan towards its common shoreline. Its headwaters
        // run between two ranges, leaving closed catchments intact.
        let fan = ((2500.0 - (v + 10240.0).abs()) / 2000.0).clamp(0.0, 1.0)
            * ((u - 15000.0) / 3000.0).clamp(0.0, 1.0);
        let to_mouth = radius - 1600.0 - u;
        let mainland = (inland * (1.0 - fan) + to_mouth * fan).max(headland);
        let cliff = ((self.field(404, x, z, 1600 * scale / 100) - 0.46) * 8.0).clamp(0.0, 1.0);
        let mut coast = Coast {
            u,
            v,
            inland: mainland,
            to_mouth,
            cliff: cliff * (1.0 - fan),
            island: false,
            rim: None,
        };
        if !self.wild {
            let island = 1450.0 + warp * 0.18 - (u - 35200.0).hypot((v - 9600.0) * 1.3);
            coast.inland = mainland.max(island);
            coast.island = island >= 0.0;
            return coast;
        }

        // Refine only the coastal band. Bays and headlands merge back into the
        // continental field on both sides, without displacing the delta arms.
        if mainland.abs() < 1450. && fan < 1. {
            let n = |key, size| self.field(key, x, z, size * scale / 100) - 0.5;
            let reach = (1. - fan) * ramp((1450. - mainland.abs()) / 1010.);
            let bays = 780. * n(1470, 564) + 344. * n(1471, 208);
            let coves = 111. * n(1472, 79) + 38. * n(1473, 27);
            coast.inland += reach * (bays + coves);
            coast.cliff = (coast.cliff + reach * (bays / 550. - 0.22)).clamp(0., 1.);
        }
        if u.abs() > 28700. && v.abs() > 2200. {
            self.offshore(&mut coast, [x, z], [i, j], scale);
        }
        coast
    }

    // One jittered candidate per ocean quadrant. The warped rim, submerged
    // slopes and lagoon all use the same signed distance. The outer 2.7 km
    // must be deep water before the neighbouring tile takes over.
    fn offshore(&self, c: &mut Coast, [x, z]: [i64; 2], [i, j]: [i64; 2], scale: i64) {
        let quadrant = u64::from(c.u < 0.) + 2 * u64::from(c.v < 0.);
        let bits = self.draw(1480 + quadrant, i, j);
        let unit = |shift: u32| ((bits >> shift) & 255) as f64 / 255.;
        let dx = c.u.abs() - (34000. + 1500. * unit(0));
        let dz = c.v.abs() - (7500. + 17000. * unit(56));
        let r = dx.hypot(dz);
        if r > 5100. {
            return;
        }
        let radius = 1140. + 370. * unit(16);
        let n = |k, span| self.field(k, x, z, span * scale / 100) - 0.5;
        // Keep the centre stable and let the seamount rejoin the deep ocean
        // radially. Only the coast gets the full lateral displacement.
        let t = ramp(r / 620.) * ramp((2750. - r) / 880.);
        let d = if t > 0. {
            let u = dx + t * (750. * n(1484, 778) + 226. * n(1485, 268));
            let v = dz + t * (750. * n(1486, 704) + 226. * n(1487, 256));
            u.hypot(v) + t * (128. * n(1488, 100) + 39. * n(1489, 35))
        } else {
            r
        };
        let kind = unit(41);
        let outer = radius - d;
        let distance = if kind < 0.3 {
            outer
        } else {
            let mut inner = radius * (0.32 + 0.28 * unit(8)) + 280. * n(1490, 440);
            if kind >= 0.6 && outer > -150. {
                // A tidal pass pinches out one side of the rim. Deflect the
                // pass along the same spatial scale as the surrounding reefs.
                let (a, b) = (unit(24) - 0.5, unit(32) - 0.5);
                let len = a.hypot(b);
                let along = (a * dx + b * dz) / len;
                let cross = (a * dz - b * dx) / len + 350. * n(1474, 390);
                let pass = ramp((along - 160.) / 420.) * ramp((390. - cross.abs()) / 330.);
                inner += (radius + 150. - inner) * pass;
            }
            let lagoon = d - inner;
            // The reef platform is much shallower than the caldera floor.
            outer.min(if kind >= 0.6 && lagoon < 0. {
                lagoon * 0.25
            } else {
                lagoon
            })
        };
        if distance <= c.inland {
            return;
        }
        c.inland = distance;
        if distance < 0. {
            return;
        }
        // Only the solid table islands use the dedicated island habitat.
        // Climate and coastal habitats continue across all the lagoon rims.
        c.island = kind < 0.3;
        if !c.island {
            let hills = ramp((n(1491, 487) + 0.37) / 0.8);
            let rough = n(1492, 132);
            let uplift = if kind < 0.6 {
                // Steep caldera rim, with a low pass between high buttresses.
                70. + 285. * hills + 38. * rough
            } else {
                // Low atoll. Broad sandy aprons on both sides of each hummock.
                c.cliff = 0.;
                7. + 39. * hills + 7. * rough
            };
            c.rim = Some(uplift);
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
        if let Some(rim) = self.rim {
            return rim * ramp(self.inland / 310.);
        }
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
        let scale = i64::from(self.scales.landform_percent);
        let n = |k, span| self.field(k, x, z, span * scale / 100) - 0.5;
        if d < 900.0 {
            if !self.wild {
                return (-(d / 10.0).ceil().max(2.0) as i64, Shelf);
            }
            // Shoals cross the main depth contours. Short ripples remain
            // visible from the water, but never create isolated dry blocks.
            let banks = 0.11 * n(1493, 214) + 0.048 * n(1494, 76);
            let ripples = 6. * n(1495, 25) * ramp(d / 55.);
            let depth = d / 10. + (banks * d.min(340.) + ripples) * ramp((900. - d) / 390.);
            return (-depth.round().max(2.) as i64, Shelf);
        }
        // A shared oceanic field takes over completely before any tile edge.
        let plate = if self.wild {
            let shift = [n(1496, 934), n(1497, 842)].map(|v| v * 3.6 * scale as f64);
            self.shifted_field(405, x, z, 2400 * scale / 100, shift)
        } else {
            self.field(405, x, z, 2400 * scale / 100)
        };
        let ridge = (1.0 - (plate - 0.34).abs() / 0.13).max(0.0);
        let trench = (1.0 - (plate - 0.76).abs() / 0.09).max(0.0);
        let rough = self.field(406, x, z, 440 * scale / 100);
        let mut floor = 590.0 + 80.0 * rough - 375.0 * ridge + 305.0 * trench;
        if self.wild {
            let folds = (1. - 6. * n(1498, 247).abs()).max(0.);
            floor += 17. * n(1499, 58) - 36. * folds;
        }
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
