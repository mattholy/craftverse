//! Static terrain controls sampled before rivers, local climate and surface
//! selection. The wind solver can sample this layer without feeding back into
//! its own precipitation. All heights here are metres before highland scaling.
use super::{Generator, memo::Grid};

pub(super) fn ramp(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

// Keep the sign: opposite flanks of the same ridge can have different profiles.
#[derive(Default, Clone, Copy)]
pub(super) struct Region {
    erosion: f64,
    selector: f64,
    ridge: f64,
    humidity: f64,
    heat: f64,
}

impl Region {
    pub fn rugged(self) -> f64 {
        1. - ramp((self.erosion.abs() - 0.06) / 0.53)
    }

    pub fn benches(self) -> f64 {
        ramp((self.erosion + 0.24) / 0.48) * ramp((0.12 - self.selector) / 0.5)
    }

    // A broad shoulder at low erosion becomes separated mesas and ravines
    // where the region is more eroded. Both tier edges have flat tangents.
    pub fn foothill_height(self, base: f64, inland: f64, dry: f64, ripple: f64) -> f64 {
        let r = self.ridge.abs();
        let lower = ramp((r - 0.19) / 0.18);
        let upper = ramp((r - 0.49) / 0.13);
        let terraces = (58. * lower + 96. * upper) * (1.15 - 0.5 * self.humidity);
        let valleys = (0.35 + 0.65 * ramp((self.ridge + 0.17) / 0.34))
            * (64. * ramp((r - 0.03) / 0.44) - 40.);
        let region = mix(valleys, terraces, self.benches());
        let shore = ramp(inland / 380.);
        let plain = ramp((self.selector + 0.1) / 0.54) * ramp((self.erosion.abs() - 0.15) / 0.47);
        let wet = plain * ramp((self.humidity - 0.54) / 0.3) * (1. - ramp(inland / 680.));
        let dune = ramp((self.heat - 0.5) / 0.24)
            * ramp((dry - 0.43) / 0.33)
            * ramp((0.61 - self.humidity) / 0.42);
        let profile = base + shore * ((1. - plain) * region + 24. * dune * ripple);
        // Rolling flood meadows on the low coastal shelf, with full relief
        // remaining outside wet regions. The coastline grades this once more.
        mix(profile, 7. + 14. * r, wet)
    }
}

impl Generator {
    pub(super) fn region_fields(&self, x: i64, z: i64) -> Region {
        thread_local! {static NODES:Grid<Region>=Grid::new(4096);}
        // A separate coarse lattice keeps these extra octaves out of the
        // per-voxel path. Interpolate signed values before folding or shaping.
        const STEP: i64 = 48;
        let scale = i64::from(self.scales.landform_percent);
        let node = |i: i64, j: i64| {
            let x = i.saturating_mul(STEP);
            let z = j.saturating_mul(STEP);
            let span = |s: i64| s * scale / 100;
            let offset = |k| {
                (self.field(k, x, z, span(620)) - 0.5) * span(470) as f64
                    + (self.field(k + 1, x, z, span(218)) - 0.5) * span(84) as f64
            };
            let warp = [offset(1340), offset(1342)];
            let signed = |k, s| self.shifted_field(k, x, z, span(s), warp) * 2. - 1.;
            // Use the unmodified regional heat and humidity. Biome zoom and
            // changes to the local lapse rate must not move the ridges.
            Region {
                erosion: signed(1344, 1630) + 0.26 * signed(1345, 573),
                selector: signed(1346, 2060),
                ridge: 0.78 * signed(1347, 453) + 0.22 * signed(1348, 161),
                humidity: self.field(4, x, z, 720),
                heat: self.field(502, x, z, 2160),
            }
        };
        let (i, j) = (x.div_euclid(STEP), z.div_euclid(STEP));
        let f = |n: i64| n.rem_euclid(STEP) as f64 / STEP as f64;
        let (a, b) = (f(x), f(z));
        NODES.with(|grid| {
            let mut region = Region::default();
            for (u, wx) in [(i, 1. - a), (i + 1, a)] {
                for (v, wz) in [(j, 1. - b), (j + 1, b)] {
                    let w = wx * wz;
                    let p = grid.get(self, u, v, || node(u, v));
                    region.erosion += w * p.erosion;
                    region.selector += w * p.selector;
                    region.ridge += w * p.ridge;
                    region.humidity += w * p.humidity;
                    region.heat += w * p.heat;
                }
            }
            region
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_flanks_and_tiers_vary_without_discontinuities() {
        let mut region = Region {
            erosion: 0.75,
            selector: -0.8,
            ..Region::default()
        };
        let height = |p: Region, r| Region { ridge: r, ..p }.foothill_height(60., 900., 0.5, 0.);
        assert_eq!(height(region, 0.4), height(region, 0.48));
        assert!(height(region, 0.4) > height(region, 0.1) + 40.);
        assert!(height(region, 0.7) > height(region, 0.4) + 70.);
        region.erosion = -region.erosion;
        assert!(height(region, 0.5) > height(region, -0.5));
        let wet = Region {
            humidity: 1.,
            selector: 0.9,
            ..region
        };
        assert!(wet.foothill_height(60., 80., 0.5, 0.) < height(wet, 0.));
        let dry = Region {
            heat: 1.,
            humidity: 0.,
            ..wet
        };
        assert!(dry.foothill_height(60., 900., 1., 1.) > height(dry, 0.) + 20.);
    }

    #[test]
    fn signed_fields_join_across_negative_tiles_and_require_versioned_recipes() {
        let g = Generator::new(42).with_wild(true);
        let saved = g.manifest().unwrap();
        assert!(Generator::restore(&saved.replace(",\"regions\":1", "")).is_err());
        let restored = Generator::restore(&saved).unwrap();
        for i in -64..64 {
            let x = i * 48;
            let p = g.region_fields(x, -48);
            let q = restored.region_fields(x - 1, -48);
            assert!((p.ridge - q.ridge).abs() < 0.04);
            assert!((p.erosion - q.erosion).abs() < 0.04);
            assert_ne!(
                p.selector,
                Generator::new(43)
                    .with_wild(true)
                    .region_fields(x, -48)
                    .selector
            );
        }
    }
}
