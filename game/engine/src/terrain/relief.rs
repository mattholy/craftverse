use super::Generator;

const REGION: i64 = 10240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangePlan {
    pub(super) percent: i64,
    pub(super) drainage: Option<u64>,
    pub summit: [i64; 2],
    pub rise: i64,
    pub spur: i64,
}

impl Generator {
    /// Prefer a deterministic range summit over a cell center when a coarse
    /// footprint would otherwise swallow a narrow peak.
    pub fn summit_in(&self, min: [i64; 2], span: i64) -> Option<[i64; 2]> {
        let width = self.range_width();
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
    fn range_width(&self) -> i64 {
        let span = if self.wild {
            8192 + (self.draw(1260, 0, 0) % 4096) as i64
        } else {
            REGION
        };
        span * i64::from(self.scales.landform_percent) / 100
    }
    pub fn range_plan(&self, i: i64, j: i64) -> Option<RangePlan> {
        thread_local! {static PLANS:super::memo::Grid<Option<RangePlan>>=super::memo::Grid::new(256);}
        PLANS.with(|grid| grid.get(self, i, j, || self.plan(i, j)))
    }
    fn plan(&self, i: i64, j: i64) -> Option<RangePlan> {
        let percent = i64::from(self.scales.landform_percent);
        let bits = self.draw(301, i, j);
        if self.wild {
            let width = self.range_width();
            let offset = |cell: i64, key| {
                cell.checked_mul(width)?
                    .checked_add((self.draw(key, i, j) % width as u64) as i64)
            };
            let summit = [offset(i, 1261)?, offset(j, 1262)?];
            let [x, z] = summit;
            // A warped boundary between crustal provinces. Prefer active belts,
            // while retaining isolated peaks and ranges on the outer shore.
            let stress = self.stress(x, z);
            if self.coast(x, z).inland < 0. || (bits >> 56) as f64 > 136. + 115. * stress {
                return None;
            }
            return Some(RangePlan {
                drainage: Some(self.draw(1300, i, j)),
                percent,
                summit,
                rise: 1450 + ((bits >> 24) % 401) as i64,
                spur: 1250 + ((bits >> 36) % 501) as i64,
            });
        }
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
            drainage: None,
            percent,
            summit,
            rise: 1450 + ((bits >> 24) % 401) as i64,
            spur: 1250 + ((bits >> 36) % 501) as i64,
        })
    }

    pub(super) fn region(&self, x: i64, z: i64) -> Option<RangePlan> {
        let width = self.range_width();
        self.range_plan(x.div_euclid(width), z.div_euclid(width))
    }

    pub(super) fn stress(&self, x: i64, z: i64) -> f64 {
        let fold =
            self.field(1263, x, z, 12300) - 0.5 + 0.22 * (self.field(1264, x, z, 3760) - 0.5);
        (1. - fold.abs() * 5.).clamp(0., 1.)
    }

    // Index by a small tile, not by the mountain containing the sample.
    // The 4.6 km halo covers every nonzero ridge, coast and drainage kernel.
    pub(super) fn ranges(&self, x: i64, z: i64) -> impl Iterator<Item = RangePlan> {
        type Nearby = [Option<RangePlan>; 9];
        thread_local! {static NEAR:super::memo::Grid<Nearby>=super::memo::Grid::new(256);}
        let (a, b) = (x.div_euclid(512), z.div_euclid(512));
        let plans = NEAR.with(|grid| {
            grid.get(self, a, b, || {
                let width = self.range_width();
                let r = 46 * i64::from(self.scales.landform_percent);
                let bounds = |v: i64| {
                    let lo = v * 512;
                    (lo.saturating_sub(r), lo.saturating_add(511 + r))
                };
                let (l, h) = bounds(a);
                let (t, d) = bounds(b);
                let mut plans = [None; 9];
                let mut n = 0;
                for i in l.div_euclid(width)..=h.div_euclid(width) {
                    for j in t.div_euclid(width)..=d.div_euclid(width) {
                        if let Some(p) = self.range_plan(i, j)
                            && (l..=h).contains(&p.summit[0])
                            && (t..=d).contains(&p.summit[1])
                        {
                            plans[n] = Some(p);
                            n += 1;
                        }
                    }
                }
                plans
            })
        });
        plans.into_iter().flatten()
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
        let amount = f64::from(self.foothills);
        if self.wild {
            // Retain long undulations while suppressing scree on meadows.
            return (0.68 * coarse + 0.44 * fine) * amount;
        }
        (coarse + fine) * amount
    }

    pub(super) fn relief(&self, x: i64, z: i64, hills: f64, inland: f64) -> f64 {
        let lowland = 24.0
            + 120.0 * self.field(1, x, z, 640 * i64::from(self.scales.landform_percent) / 100)
            + 12.0 * self.field(2, x, z, i64::from(self.scales.detail_m));
        let dry = self.aridity(x, z);

        let plateau = ((dry - 0.7) * 8.0).clamp(0.0, 1.0);
        let layers = self.field(510, x, z, 450) * 4.0;

        if self.wild {
            let region = self.region_fields(x, z);
            let sand = region.sand(dry);
            let rock = super::region::ramp((dry - 0.70) / 0.115);
            let hills = hills * (1. - 0.8 * sand - 0.65 * rock).max(0.2);
            let ripple = if sand > 0. { self.dunes(x, z) } else { 0. };
            let mesa = if rock > 0. {
                self.tableland(x, z, layers)
            } else {
                0.
            };
            let base = lowland + hills + rock * mesa;
            let lowland = region.foothill_height(base, inland, dry, ripple);
            let mut height = lowland;
            for plan in self.ranges(x, z) {
                let u = (x - plan.summit[0]) as f64 * 100. / plan.percent as f64;
                let v = (z - plan.summit[1]) as f64 * 100. / plan.percent as f64;
                let t = ((4500. - u.hypot(v)) / 1250.).clamp(0., 1.);
                if t > 0. {
                    height = height.max(
                        lowland
                            + (self.massif([x, z], plan, [u, v], hills, region) - lowland)
                                * t
                                * t
                                * (3. - 2. * t),
                    );
                }
            }
            let crags = self.escarpments(x, z, height, region);
            let height = crags + (height - crags) * (0.9 * sand + 0.68 * rock);
            // Ease the highland gain into the coastal shelf before the
            // shoreline grade. Low beaches, estuaries and cliffs keep their
            // own profile. No minimum distance from the sea for a summit.
            return height
                - (height - 215.).max(0.) * (1. - super::region::ramp(inland / 1100.)) * 0.83;
        }
        let terrace = layers.floor() + (layers.fract() * 4.0).min(1.0);
        let ripple = self.field(509, x, z, 100);
        let dune = 12.0 * ripple * ((dry - 0.5) * 8.0).clamp(0.0, 1.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wild_ranges_cross_the_index_and_reach_the_coast() {
        let mut coastal = false;
        let mut crossed = false;
        let mut offsets = std::collections::BTreeSet::new();
        for seed in 0..32 {
            let g = Generator::new(seed).with_wild(true);
            let width = g.range_width();
            for i in -3..=3 {
                for j in -3..=3 {
                    let Some(p) = g.range_plan(i, j) else {
                        continue;
                    };
                    let [x, z] = p.summit;
                    assert_eq!(g.summit_in([x, z], 1), Some([x, z]));
                    offsets.insert(x.rem_euclid(width) * 8 / width);
                    if g.coast(x, z).inland < 3000. && g.column(x, z).height > 1400 {
                        coastal = true
                    }
                    if x.rem_euclid(width) < 180 {
                        let a = g.column(i * width - 1, z).height;
                        let b = g.column(i * width, z).height;
                        crossed |= a > 1000 && b > 1000 && a.abs_diff(b) < 15;
                    }
                }
            }
        }
        assert!(coastal && crossed);
        assert_eq!(offsets.len(), 8);
    }
}
