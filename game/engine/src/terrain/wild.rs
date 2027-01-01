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
            // A continental divide displaces the inner shelf. Avoid cutting
            // a fjord straight up to the summit or through a hanging valley.
            let divide = 2060. - distance * 0.92;
            let overlap = (450. - (shore - divide).abs()).max(0.);
            shore = shore.max(divide) + overlap * overlap / 1800.;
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
        // Work in the range frame. The long axis carries a string of
        // asymmetric crests; the transverse profile eases into the piedmont.
        // Horizontal support accounts for the extra vertical stretch above
        // the highland datum. The outer 4.5 km taper is shared with relief().
        let rugged = region.rugged();
        let length = 3380. + 990. * fraction(16);
        let width = 1890. + 920. * fraction(24);
        let foot = ramp(radius / 970.);
        let warp = foot * (n(1111, 980) * 630. + n(1112, 470) * 162.);
        let axis = a + warp * 0.41;
        let cross = b + warp;
        let along = axis.abs() / length;
        let spacing = if axis < 0. {
            0.33 + fraction(32) * 0.19
        } else {
            0.38 + fraction(40) * 0.22
        };
        let saddle = (1. - (along / spacing * 2. - 1.).abs()).max(0.);
        let crest =
            1. - along * (0.34 + 0.56 * along) - (0.085 + 0.105 * fraction(56)) * ramp(saddle);
        // A broad shoulder and narrower folded spine share the same axis.
        // Only some ridges develop a flat hanging bench.
        let flank = cross.abs() / width;
        let body = (1. - flank - along * along).max(0.);
        let spine = (crest - flank * (1.06 + 0.23 * rugged)).max(0.);
        let shoulder = 0.53 * ramp(body * 1.63);
        let mut uplift = spine.max(shoulder * (0.65 + 0.35 * region.benches()));
        for sign in [-1., 1.] {
            let root = if sign < 0. {
                fraction(32)
            } else {
                fraction(40)
            };
            let u = axis - sign * length * (0.19 + 0.23 * root);
            let v = cross + sign * width * (0.43 + 0.23 * root);
            let tilt = 0.38 + 0.5 * root;
            let branch = 0.61 + 0.19 * root
                - (v - u * tilt).abs() / width
                - (u + v * tilt).abs() / (length * 0.89);
            uplift = uplift.max(branch);
        }
        // Keep short-wavelength detail in metres so it won't grow with
        // mountain height. Etch the upper crests before the foothill pass.
        let ribs = (0.22 - n(1113, 565).abs()) * 272.
            + (0.20 - n(1114, 206).abs()) * 88.
            + (0.19 - n(1115, 77).abs()) * 28.
            + n(1116, 27) * 4.;
        let flutes = (0.26 - (n(1117, 820) + 0.34 * n(1118, 367)).abs()) * 370.;
        let detail = (ribs + flutes) * (0.58 + 0.62 * rugged) + hills * 0.42;
        let cap = ramp((uplift - 0.62) / 0.31) * ramp(radius / 220.);
        let notch = (n(1135, 188) + 0.4 * n(1136, 81)).abs();
        let relief = plan.rise as f64 * uplift + detail * ramp(radius / 470.) * ramp(uplift * 5.)
            - cap * notch * (104. + 72. * rugged);
        // A wide trough precedes the 600 m channel incision. Only the
        // floodplain follows short meanders; a kilometre-high valley wall
        // must not follow every bend of the river at full amplitude.
        let channel = (u - 3072.).hypot(v - v.clamp(-2400., 2000.));
        let head = (u - 2400.).hypot(v + 1900.);
        let trough = ramp((channel.min(head) - 140.) / 1470.);
        let relief = relief * (0.15 + 0.85 * trough);
        let basin = 42. + 0.000002 * (u - 2900.).powi(2) + 0.000002 * v * v;
        basin + relief
    }

    pub(super) fn escarpments(&self, x: i64, z: i64, raw: f64, region: Region) -> f64 {
        let n = |k, s| self.field(k, x, z, s) - 0.5;
        let low = ramp((520. - raw) / 260.);
        let compression = self.stress(x, z);
        let belt = low * compression.powi(3) * ramp((n(1266, 2850) + 0.05) * 4.) * 460.;
        let fold = n(1120, 318) + 0.31 * n(1121, 126) + 0.10 * n(1122, 47) + 0.028 * n(1123, 16);
        let strength = ramp((n(1151, 490) - 0.15) * 4.5) * (0.24 + 0.76 * region.rugged());
        let ridge = (1. - fold.abs() * 3.8).max(0.);
        let relief = strength * (ridge * ridge * 123. + ramp((fold - 0.08) * 22.) * 40.);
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
