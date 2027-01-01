use super::{Algorithm, Dimension, Environment, Habitat, Sample};
use crate::{
    coords::Block,
    terrain::{Generator, Material},
};
use serde::{Deserialize, Serialize};

/// Shape and altitude anchors in blocks. A single column has at most one island.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Archipelago {
    pub center_y: i32,
    pub radius: u16,
    pub void_radius: u16,
    pub spacing: u16,
    pub heights: [i32; 2],
}

impl Archipelago {
    pub(super) fn valid(&self, [min, end]: [i64; 2]) -> bool {
        let [lo, hi] = self.heights;
        (32..=4096).contains(&self.radius)
            && self.void_radius >= (3 * self.radius).div_ceil(2)
            && (96..=8192).contains(&self.spacing)
            && lo <= hi
            && [lo, hi, self.center_y]
                .into_iter()
                .all(|y| min <= i64::from(y) - 4 && end >= i64::from(y) + 3)
    }

    fn scaled([min, end]: [i64; 2]) -> Self {
        let fifth = (end - min) / 5;
        Self {
            center_y: (min + (end - min) / 2) as i32,
            radius: 192,
            void_radius: 768,
            spacing: 384,
            heights: [(min + fifth.max(4)) as i32, (end - 1 - fifth.max(2)) as i32],
        }
    }

    fn outer(self, g: &Generator, x: i64, z: i64) -> Option<Island> {
        // Search around the query, never clip a shape to its owner's cell.
        // Keep the sub-cell offsets precise even at the i64 coordinate limits.
        let step = i64::from(self.spacing);
        let size = step as f64;
        let (i, j) = (x.div_euclid(step), z.div_euclid(step));
        let (u, v) = (x.rem_euclid(step), z.rem_euclid(step));
        let [lo, hi] = self.heights.map(f64::from);
        let gap = size * 0.035;
        let mut best = Island {
            edge: -gap,
            radius: 0.,
            anchor: 0.,
            small: false,
        };
        let mut next = -gap;
        let mut offer = |candidate: Island| {
            if candidate.edge > best.edge {
                next = best.edge;
                best = candidate;
            } else {
                next = next.max(candidate.edge);
            }
        };
        let mut noise = None;
        for di in -1..=1 {
            for dj in -1..=1 {
                let bits = g.draw(700, i + di, j + dj);
                // A few empty patches open up the ocean of void between clusters.
                if bits & 7 == 0 {
                    continue;
                }
                let unit = |shift: u32| f64::from((bits >> shift) as u8) / 255.;
                let dx = (u - di * step) as f64 - size * (0.08 + 0.84 * unit(3));
                let dz = (v - dj * step) as f64 - size * (0.08 + 0.84 * unit(11));
                let mut r = size * (0.14 + 0.30 * unit(19));
                // Both satellites and their rough shorelines fit inside 1.9r.
                if dx * dx + dz * dz > (r * 1.9 + gap).powi(2) {
                    continue;
                }
                let inner = f64::from(self.void_radius);
                if x.unsigned_abs().max(z.unsigned_abs())
                    < u64::from(self.void_radius) + u64::from(self.spacing) * 2
                {
                    let available = length(x as f64 - dx, z as f64 - dz) - inner;
                    r = r.min(available / 1.9);
                    if r < size * 0.05 {
                        continue;
                    }
                }
                let anchor = lo + (hi - lo) * (f64::from((bits >> 27) as u16) / 65535.);
                let (a, b) = (unit(43) - 0.5, unit(51) - 0.5);
                let norm = length(a, b);
                let (p, q) = ((dx * a + dz * b) / norm, (dz * a - dx * b) / norm);
                let rough = *noise.get_or_insert_with(|| shoreline(g, x, z, step / 3));
                let minor = 1.05 + 0.5 * unit(56);
                offer(Island {
                    edge: r * (1. + rough) - length(p, q * minor),
                    radius: r,
                    anchor,
                    small: r < size * 0.19,
                });
                let satellites = g.draw(701, i + di, j + dj);
                for side in [-1., 1.] {
                    let s = if side < 0. {
                        satellites
                    } else {
                        satellites >> 32
                    };
                    if s & 3 == 0 {
                        continue;
                    }
                    let radius = r * (0.12 + 0.18 * f64::from((s >> 2) as u8) / 255.);
                    let lateral = r * (f64::from((s >> 10) as u8) / 255. - 0.5);
                    let edge = radius * (1. + rough) - length(p - side * 1.39 * r, q - lateral);
                    let rise = (f64::from((s >> 18) as u8) / 255. - 0.5) * r * 1.7;
                    offer(Island {
                        edge,
                        radius,
                        anchor: (anchor + rise).clamp(lo, hi),
                        small: true,
                    });
                }
            }
        }
        // Where two outlines approach, erode both with a continuous clearance
        // field. A column cannot switch altitudes in the middle of an island.
        best.edge -= next + gap;
        (best.edge > 0.).then_some(best)
    }
}

fn length(x: f64, z: f64) -> f64 {
    (x * x + z * z).sqrt()
}

// Shared multi-scale erosion in world coordinates. Its absolute value is at
// most 0.4, so no neighboring candidate beyond the 3x3 search can contribute.
fn shoreline(g: &Generator, x: i64, z: i64, scale: i64) -> f64 {
    (g.field(702, x, z, scale) - 0.5) * 0.47
        + (g.field(703, x, z, scale / 3) - 0.5) * 0.24
        + (g.field(704, x, z, (scale / 12).max(2)) - 0.5) * 0.09
}

struct Island {
    edge: f64,
    radius: f64,
    anchor: f64,
    small: bool,
}

impl<'a> Dimension<'a> {
    /// Inclusive bottom and top, and the habitat variation at this column.
    pub fn island(&self, x: i64, z: i64) -> Option<(i64, i64, i32)> {
        if self.kind.algorithm != Algorithm::Islands {
            return None;
        }
        let bounds = self.kind.bounds;
        let plan = self
            .kind
            .archipelago
            .unwrap_or_else(|| Archipelago::scaled(bounds));
        let g = &self.generator;
        let core = x.unsigned_abs().max(z.unsigned_abs()) < u64::from(plan.void_radius)
            && length(x as f64, z as f64) < f64::from(plan.void_radius);
        let mut gain = 1.;
        let island = if core {
            let radius = f64::from(plan.radius);
            let distance = length(x as f64, z as f64);
            if distance >= radius * 1.4 {
                return None;
            }
            let edge =
                radius * (1. + shoreline(g, x, z, i64::from(plan.radius) * 2 / 3)) - distance;
            if edge <= 0. {
                return None;
            }
            // Anchor the origin, then recover the full relief gradually.
            gain = (distance / radius * 1.8).min(1.);
            Island {
                edge,
                radius,
                anchor: f64::from(plan.center_y),
                small: false,
            }
        } else {
            plan.outer(g, x, z)?
        };
        let Island {
            radius,
            edge,
            anchor,
            small,
        } = island;
        let depth = edge / radius;
        let zone = if core {
            0
        } else if small {
            250
        } else if depth < 0.12 {
            900
        } else if depth > 0.45 {
            500
        } else {
            700
        };
        let span = (radius as i64).max(30);
        let broad = g.field(705, x, z, span / 2) - 0.5;
        let folds = g.field(706, x, z, span / 5) - 0.5;
        let rock = g.field(707, x, z, span / 15) - 0.5;
        // Roll down the outer rim, keeping the high country uneven. Scale the
        // relief to the available height before rounding to whole blocks.
        let rim = (1. - depth * 2.4).max(0.);
        let lift = (broad * 0.23 + folds * 0.095 + rock * 0.034 - rim * rim * 0.16) * gain;
        let vertical = radius.min((anchor - bounds[0] as f64 - 1.).max(0.) * 0.62);
        let relief = if lift > 0. {
            vertical.min((bounds[1] as f64 - anchor - 3.).max(0.) * 5.)
        } else {
            vertical
        };
        let top = (anchor + lift * relief).round() as i64;
        // A thin lip and deeper ridges break the underside into hanging spurs.
        let keel = g.field(708, x, z, span / 4);
        let thickness =
            vertical * (0.08 * depth.sqrt() + 0.20 * depth + depth * depth * (0.13 + 0.40 * keel));
        Some((top - thickness.round() as i64, top, zone))
    }

    pub(super) fn sky(&self, at: Block) -> Sample<'a> {
        let [x, _, z] = at.0;
        self.sky_at(at, self.island(x, z))
    }

    pub(super) fn sky_at(&self, at: Block, island: Option<(i64, i64, i32)>) -> Sample<'a> {
        let y = at.0[1];
        let e = Environment {
            habitat: Habitat::Sky,
            temperature: 30,
            moisture: 0,
            elevation: y as i32,
            depth: 0,
            variation: island.map_or(0, |(_, _, v)| v),
        };
        let biome = if island.is_some() || self.kind.algorithm == Algorithm::Empty {
            self.select(at, e)
        } else {
            None
        };
        let material = island.and_then(|(bottom, top, _)| {
            if y == top {
                Some(biome.and_then(|b| b.surface).unwrap_or(Material::Starstone))
            } else if (bottom..top).contains(&y) {
                Some(Material::Starstone)
            } else {
                None
            }
        });
        Sample {
            at,
            environment: e,
            material,
            mineral: None,
            biome,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::dimensions::{Catalog, Realm};
    use serde_json::json;

    const PLAN: Archipelago = Archipelago {
        center_y: 3,
        radius: 96,
        void_radius: 300,
        spacing: 192,
        heights: [-150, 180],
    };

    fn catalog(bounds: [i64; 2], plan: Option<Archipelago>) -> Result<Catalog, String> {
        let data = json!({
            "version": 1,
            "dimensions": [{"id":"drift:dimension:sky", "algorithm":"Islands", "bounds":bounds, "archipelago":plan}],
            "biomes": [{"id":"drift:biome:crag","targets":["drift:dimension:sky"],"habitat":"Sky","weight":1}],
            "templates": [{"id":"drift:template:map", "start":"drift:world:home",
                "instances":[{"id":"drift:world:home","dimension":"drift:dimension:sky","salt":963}]}]
        });
        Catalog::freeze([("drift", data.to_string().as_str())])
    }

    #[test]
    fn catalog_rejects_clipped_or_reversed_profiles() {
        let bounds = [-256, 256];
        for plan in [
            Archipelago { radius: 31, ..PLAN },
            Archipelago {
                void_radius: 143,
                ..PLAN
            },
            Archipelago {
                spacing: 95,
                ..PLAN
            },
            Archipelago {
                heights: [8, 7],
                ..PLAN
            },
            Archipelago {
                heights: [-200, 254],
                ..PLAN
            },
            Archipelago {
                center_y: -253,
                ..PLAN
            },
        ] {
            assert!(catalog(bounds, Some(plan)).is_err(), "{plan:?}");
        }
        let tier = Archipelago {
            heights: [-30, -30],
            ..PLAN
        };
        assert!(catalog(bounds, Some(tier)).is_ok());
    }

    fn world(catalog: &Catalog, seed: u64) -> Realm<'_> {
        Realm::new(
            "local:save:test".to_owned().try_into().unwrap(),
            catalog,
            "drift:template:map",
            Generator::new(seed),
        )
        .unwrap()
    }

    #[test]
    fn center_stays_anchored_while_shoreline_and_keel_vary_with_seed() {
        let c = catalog([-256, 256], Some(PLAN)).unwrap();
        let mut outlines = std::collections::BTreeSet::new();
        for seed in 0..12 {
            let realm = world(&c, seed);
            let (d, _) = realm.start();
            let (bottom, top, zone) = d.island(0, 0).unwrap();
            assert_eq!((top, zone), (3, 0));
            assert_eq!(d.safe_entry(), Some(Block([0, 4, 0])));
            assert!(bottom < top - 10);
            assert!(
                d.sample(Block([0, bottom - 1, 0]))
                    .unwrap()
                    .material
                    .is_none()
            );
            let edge = (0..300).rfind(|&x| d.island(x, 0).is_some()).unwrap();
            assert!((57..=135).contains(&edge));
            let (base, surface, _) = d.island(edge, 0).unwrap();
            assert!(surface - base < top - bottom);
            outlines.insert((edge, bottom));
            for x in (-299..300).step_by(13) {
                for z in (-299..300).step_by(13) {
                    if (136 * 136..300 * 300).contains(&(x * x + z * z)) {
                        assert_eq!(d.island(x, z), None);
                    }
                }
            }
        }
        assert!(outlines.len() > 8);
    }

    #[test]
    fn clusters_cross_sampling_cells_without_height_switches() {
        let c = catalog([-256, 256], Some(PLAN)).unwrap();
        let realm = world(&c, 13);
        let (d, _) = realm.start();
        let mut seam_crossings = 0;
        let mut zones = std::collections::BTreeSet::new();
        let (mut low, mut high) = (i64::MAX, i64::MIN);
        for j in -12..=12 {
            let z = j * i64::from(PLAN.spacing);
            for x in (-2400..2400).step_by(4) {
                let Some((base, top, zone)) = d.island(x, z) else {
                    continue;
                };
                if zone == 0 {
                    continue;
                }
                zones.insert(zone);
                low = low.min(top);
                high = high.max(top);
                if let Some((other_base, other_top, _)) = d.island(x, z - 1) {
                    assert!(base.abs_diff(other_base) < 10 && top.abs_diff(other_top) < 10);
                    seam_crossings += 1;
                }
            }
        }
        assert_eq!(
            zones,
            std::collections::BTreeSet::from([250, 500, 700, 900])
        );
        assert!(seam_crossings > 100 && low < -100 && high > 130);
    }

    #[test]
    fn small_and_offset_dimensions_respect_bounds_at_extreme_coordinates() {
        for bounds in [[-20, -12], [800, 1000], [-1024, 3072]] {
            let c = catalog(bounds, None).unwrap();
            let realm = world(&c, 7);
            let (d, _) = realm.start();
            assert_eq!(d.island(0, 0).unwrap().1, (bounds[0] + bounds[1]) / 2);
            let mut land = 0;
            for z in [i64::MIN, i64::MAX] {
                for offset in (0..32_768).step_by(29) {
                    let x = i64::MIN + offset;
                    if let Some((base, top, _)) = d.island(x, z) {
                        assert!(base > bounds[0] && base <= top && top + 2 < bounds[1]);
                        land += 1;
                    }
                }
            }
            assert!(land > 0);
        }
    }
}
