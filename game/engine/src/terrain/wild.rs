//! Fields are evaluated in world coordinates. No generation pass needs to
//! have visited the upstream chunk or the other side of a fault first.
use super::{Block, Column, Generator, Material, RangePlan, ocean::Coast};

use super::region::{Region, ramp};

impl Generator {
    // Keep the regional mouths and summit watersheds. Between them a warped
    // continental shelf cuts fjords and inland seas into the old land mass.
    pub(super) fn shoreline(&self, x: i64, z: i64) -> Coast {
        let mut c = self.coast(x, z);
        if !self.wild || c.inland < 0. {
            return c;
        }
        let shift = [
            (self.field(1100, x, z, 260) - 0.5) * 220.,
            (self.field(1101, x, z, 213) - 0.5) * 185.,
        ];
        let f = |k, s| self.shifted_field(k, x, z, s, shift) - 0.5;
        let signed =
            0.235 + f(1132, 762) + 0.38 * f(1103, 327) + 0.12 * f(1104, 106) + 0.027 * f(1105, 27);
        // The inland shelf may approach either kind of river, but must
        // fade out before it cuts the channel. Keep the outer coast intact.
        let protect = |shore: f64, d: f64| {
            shore.max((216. - d).max(0.) + shore.min(0.) * ramp((d - 216.) / 360.))
        };
        let mut shore = signed * 1680.;
        for plan in self.ranges(x, z) {
            let [a, b] = plan.summit;
            let distance = ((x - a) as f64).hypot((z - b) as f64) * 100. / plan.percent as f64;
            shore = shore.max(960. - distance);
            if plan.near_river(x, z) {
                shore = protect(shore, plan.bank(x, z).distance);
            }
        }
        if let Some(bank) = c.estuary() {
            shore = protect(shore, bank.distance);
        }
        // Fade the secondary field before the outer shore, including
        // offshore islands and the shared estuary.
        shore = shore.max(1300. - c.inland);
        if shore * 1.4 < c.inland {
            // Reach full elevation within a few hundred metres of this shelf.
            c.inland = if shore > 0. { shore * 1.4 } else { shore };
            c.cliff = ramp((f(1106, 228) + 0.09) * 5.);
        }
        c
    }

    pub(super) fn massif(
        &self,
        [x, z]: [i64; 2],
        plan: RangePlan,
        [u, v]: [f64; 2],
        hills: f64,
        region: Region,
    ) -> f64 {
        let [sx, sz] = plan.summit;
        let bits = self.draw(1110, sx, sz);
        let fraction = |n: u32| ((bits >> n) & 255) as f64 / 255.;
        // Normalize a random direction instead of using a fixed east-west axis.
        let dx = fraction(0) - 0.5;
        let dz = fraction(8) - 0.5;
        let len = dx.hypot(dz);
        let a = (u * dx + v * dz) / len;
        let b = (v * dx - u * dz) / len;
        let radius = u.hypot(v);
        let n = |k, s| self.field(k, x, z, s) - 0.5;
        let warp = ramp(radius / 620.) * (n(1111, 640) * 740. + n(1112, 240) * 152.);
        let axis = a + warp * 0.53;
        let cross = b + warp;
        let length = 1550. + fraction(16) * 2480.;
        let width = 680. + fraction(24) * 1430.;
        let spine = 1. - (axis / length).abs() - (cross / width).abs();
        let fork = 0.63 + 0.21 * fraction(32);
        let branch = |sign: f64, offset: f64| {
            let along = axis - sign * offset;
            fork - (cross - sign * along * (0.48 + fraction(40))).abs() / (width * 0.69)
                - along.abs() / 2650.
        };
        // Neighbouring cirques share a saddle instead of ending each range
        // in a single cone. The folded field cuts secondary ridges through
        // the foothills; the regional envelope pins the summit and coast.
        let relief = n(1117, 861) + 0.43 * n(1118, 372) + 0.16 * n(1119, 134);
        let crest = (1. - relief.abs() * 2.7).max(0.);
        let envelope = ramp((3950. - radius) / 2200.) * ramp(radius / 590.);
        let chain = envelope * (0.12 + (0.23 + 0.45 * fraction(56)) * crest + 0.25 * n(1135, 860));
        let spur = |sign: f64, offset: f64| {
            let da = (axis - sign * offset).abs();
            let db = (cross + sign * width * 0.36).abs();
            0.87 - da / length - db / (1.23 * width)
        };
        let cone = (1. - radius / (1200. + fraction(16) * 1500.)).max(0.);
        let uplift = spine
            .max(chain)
            .max(spur(1., length * 0.57))
            .max(spur(-1., length * 0.64))
            .max(branch(1., 580.))
            .max(branch(-1., 940.))
            .clamp(0., 1.);
        // Blend profiles spatially, including within a single range. The
        // taper keeps the indexed summit fixed for coarse horizon sampling.
        let rugged = region.rugged();
        let foot = ramp(radius / 760.);
        let shoulder = (0.68 - radius / 5200.).max(0.) * ramp((3100. - radius) / 980.);
        let plateau = region.benches() * foot;
        let narrow = spine.max(cone * 0.65).max(0.42 * uplift);
        let eroded = narrow + (uplift - narrow) * (0.18 + 0.82 * rugged);
        let uplift = eroded + (shoulder - eroded).max(0.) * plateau;
        // Ease the sharp intersection of the two ridge faces over the last
        // few coarse samples. Keep a sloping crest even at maximum erosion.
        let uplift = uplift + (1. - uplift) * (1. - ramp(radius / 130.)) * (0.32 - 0.16 * rugged);
        // Several octaves of sharp ribs, fading at the summit and valley floor.
        let ribs = (0.37 - n(1113, 369).abs()) * 0.62
            + (0.18 - n(1114, 138).abs()) * 0.32
            + (0.16 - n(1115, 49).abs()) * 0.15
            + n(1116, 21) * 0.038;
        let ribs = ribs * (0.58 + rugged * 1.35) - 0.15;
        let ridge = uplift + uplift * (1. - uplift) * ribs;
        let basin = 42. + 0.000002 * (u - 2900.).powi(2) + 0.000002 * v * v;
        basin + plan.rise as f64 * ridge + hills * (1. - uplift) * (1. + 9. * uplift)
    }

    pub(super) fn escarpments(&self, x: i64, z: i64, raw: f64, region: Region) -> f64 {
        let n = |k, s| self.field(k, x, z, s) - 0.5;
        let low = ramp((520. - raw) / 260.);
        let compression = self.stress(x, z);
        let belt = low * compression.powi(3) * ramp((n(1266, 2850) + 0.05) * 4.) * 460.;
        let fold = n(1120, 318) + 0.31 * n(1121, 126) + 0.10 * n(1122, 47) + 0.028 * n(1123, 16);
        let strength = ramp((n(1151, 490) - 0.15) * 4.5) * (0.24 + 0.76 * region.rugged());
        let ridge = (1. - fold.abs() * 3.8).max(0.);
        let relief = strength * (ridge * ridge * 182. + ramp((fold - 0.08) * 34.) * 52.);
        let fault = (n(1125, 122) + 0.25 * n(1126, 49) + 0.048 * n(1127, 16)).abs();
        let incision = ramp((0.048 - fault) * 32.) * ramp((n(1128, 188) - 0.05) * 6.);
        raw + belt + low * relief
            - strength * incision * raw.clamp(0., 52.) * ramp((1320. - raw) / 320.)
    }

    // A level stream winds inside a wider vaulted passage. Water fills only
    // the trough, leaving dry banks and a navigable air space overhead.
    pub(super) fn karst(&self, c: Column, Block([x, y, z]): Block) -> Option<Option<Material>> {
        let depth = c.height.saturating_sub(y);
        if depth < 3 {
            return None;
        }
        let dy = (y.rem_euclid(80) + 37) % 80 - 16;
        let level = (y.saturating_sub(dy)).div_euclid(80);
        let domain = 1140 ^ (level as u64).wrapping_mul(0x517cc1b727220a95);
        if (-3..=10).contains(&dy) && depth >= 5 {
            let path = (self.field(domain, x, z, 107) - 0.5
                + 0.28 * (self.field(domain ^ 1, x, z, 39) - 0.5))
                .abs();
            let width = 0.053 + 0.042 * self.field(domain ^ 2, x, z, 52);
            let r = path / width;
            if r * r + ((dy as f64 - 3.) / 7.).powi(2) < 1. {
                if dy <= 0 && r > 0.52 {
                    return Some(Some(Material::Rock));
                }
                return Some((dy <= 0).then_some(Material::Water));
            }
        }
        let hollow = self.volume(1143, [x, y, z]);
        let threshold = 0.70 + 0.065 * (1. - ramp(depth as f64 / 12.));
        if hollow > threshold {
            return Some(None);
        }
        None
    }
}
