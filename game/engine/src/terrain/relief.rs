use super::Generator;

const REGION: i64 = 10240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangePlan {
    pub(super) percent: i64,
    pub summit: [i64; 2],
    pub rise: i64,
    pub spur: i64,
}

impl Generator {
    /// Prefer a deterministic range summit over a cell center when a coarse
    /// footprint would otherwise swallow a narrow peak.
    pub fn summit_in(&self, min: [i64; 2], span: i64) -> Option<[i64; 2]> {
        let width = REGION * i64::from(self.scales.landform_percent) / 100;
        if !(1..=width * 4).contains(&span) {
            return None;
        }
        let [x, z] = min;
        let (ex, ez) = (x.checked_add(span)?, z.checked_add(span)?);
        for i in x.div_euclid(width)..=(ex - 1).div_euclid(width) {
            for j in z.div_euclid(width)..=(ez - 1).div_euclid(width) {
                if let Some(p) = self.range_plan(i, j)
                    && (x..ex).contains(&p.summit[0])
                    && (z..ez).contains(&p.summit[1])
                {
                    return Some(p.summit);
                }
            }
        }
        None
    }
    pub fn range_plan(&self, i: i64, j: i64) -> Option<RangePlan> {
        let percent = i64::from(self.scales.landform_percent);
        let bits = self.draw(301, i, j);
        if bits.is_multiple_of(4) {
            return None;
        }
        let center = |cell: i64, n: u64| {
            cell.checked_mul(REGION * percent / 100)?
                .checked_add((4608 + (n % 1024) as i64) * percent / 100)
        };
        let summit = [center(i, bits >> 3)?, center(j, bits >> 14)?];
        // Reserve room for the range, tributary and closed lake.
        if self.coast(summit[0], summit[1]).inland < 6300.0 {
            return None;
        }
        Some(RangePlan {
            percent,
            summit,
            rise: 1450 + ((bits >> 24) % 401) as i64,
            spur: 1250 + ((bits >> 36) % 501) as i64,
        })
    }

    pub(super) fn region(&self, x: i64, z: i64) -> Option<RangePlan> {
        let width = REGION * i64::from(self.scales.landform_percent) / 100;
        self.range_plan(x.div_euclid(width), z.div_euclid(width))
    }

    // Lithology has its own spatial scale. Ecological settings cannot move a terrace.
    pub(super) fn aridity(&self, x: i64, z: i64) -> f64 {
        self.field(
            508,
            x,
            z,
            2200 * i64::from(self.scales.landform_percent) / 100,
        )
    }

    /// Fold a broad, warped field into ridgelines. Erosion suppresses the
    /// ridge and its secondary spurs together, leaving room for plains.
    pub(super) fn hills(&self, x: i64, z: i64) -> f64 {
        if self.foothills == 0 {
            return 0.;
        }
        let smooth = |t: f64| {
            let t = t.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let noise = |key, span| self.field(key, x, z, span) - 0.5;
        let warp = |key| noise(key, 119) * 60. + noise(key + 1, 41) * 13.;
        let shift = [warp(920), warp(922)];
        let f = |key, span| self.shifted_field(key, x, z, span, shift) - 0.5;
        let erosion = smooth(0.45 + f(924, 386) * 1.1 + f(925, 132) * 0.55);
        let ridge = 1. - (f(926, 191) * 2. + f(927, 79) * 0.54).abs();
        let folds = smooth((ridge - 0.24) / 0.76) - 0.32;
        let coarse = folds * (1. - 0.84 * erosion) + 0.30 * f(928, 71);
        let fine =
            (0.18 * f(929, 35) + 0.073 * f(930, 16) + 0.034 * f(931, 8)) * (1. - 0.56 * erosion);
        (coarse + fine) * f64::from(self.foothills)
    }

    pub(super) fn relief(&self, x: i64, z: i64, hills: f64) -> f64 {
        let lowland = 24.0
            + 120.0 * self.field(1, x, z, 640 * i64::from(self.scales.landform_percent) / 100)
            + 12.0 * self.field(2, x, z, i64::from(self.scales.detail_m));
        let dry = self.aridity(x, z);
        let dune = 12.0 * self.field(509, x, z, 100) * ((dry - 0.5) * 8.0).clamp(0.0, 1.0);
        let plateau = ((dry - 0.7) * 8.0).clamp(0.0, 1.0);
        let layers = self.field(510, x, z, 450) * 4.0;
        let terrace = layers.floor() + (layers.fract() * 4.0).min(1.0);
        let lowland = lowland + dune + terrace * 24.0 * plateau + hills;
        let Some(plan) = self.region(x, z) else {
            return lowland;
        };
        let u = (x - plan.summit[0]) as f64 * 100.0 / plan.percent as f64;
        let v = (z - plan.summit[1]) as f64 * 100.0 / plan.percent as f64;
        // Vanish before the region boundary so both sides share the lowland field.
        let blend = ((4200.0 - u.abs().max(v.abs())) / 800.0).clamp(0.0, 1.0);
        if blend == 0.0 {
            return lowland;
        }
        if self.wild {
            let mountain = self.massif(x, z, plan, u, v, hills);
            return lowland + (mountain - lowland) * blend;
        }
        let peak = plan.rise as f64;
        let spur = plan.spur as f64;
        // Preserve the summit position while bending the watershed.
        let scale = i64::from(self.scales.landform_percent);
        let warp = |domain| {
            (self.field(domain, x, z, 840 * scale / 100) - 0.5) * 780.0
                + (self.field(domain + 1, x, z, 310 * scale / 100) - 0.5) * 170.0
        };
        let fade = (v.abs() / 1200.0).min(1.0);
        let lateral = (u.abs() / 1600.0).min(1.0);
        let a = u + warp(310) * fade * lateral;
        let b = v + warp(312) * fade * lateral;
        let spine = (1.0 - b.abs() / 2300.0).max(0.0);
        let secondary = 0.76 * (1.0 - (b - spur).abs() / 1550.0).max(0.0);
        let ridge = (spine.max(secondary) - a.abs() / 2900.0).max(0.0);
        // A diagonal western spur joins the secondary summit.
        let branch = (0.76 - ((b - spur - a * 0.48).abs() / 1000.0) - a.abs() / 3500.0).max(0.0);
        let uplift = ridge.max(branch);
        let roughness = (self.field(302, x, z, i64::from(self.scales.detail_m) * 15 / 8) - 0.5)
            * (24.0 + 300.0 * fade * lateral)
            * uplift
            * (1.0 - uplift);
        let basin = 42.0 + 0.000002 * (u - 2900.0).powi(2) + 0.000002 * v * v;
        // Fold the flanks across the watershed too. The envelope vanishes
        // at the summit and basin, without reserving a path up the ridge.
        let flanks = hills * 12. * uplift * (1. - uplift);
        let mountain = basin + peak * uplift + roughness + flanks;
        lowland + (mountain - lowland) * blend
    }
}
