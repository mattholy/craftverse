//! Long-term circulation. Sample only the unincised terrain here: river width
//! depends on precipitation, so this layer must never request a full column.
use super::{Generator, Wind, memo::Grid};

const STEP: i64 = 512;
const HOPS: usize = 16;

#[derive(Clone, Copy, Default, Debug)]
struct Node {
    wind: [f64; 2],
    height: f64,
    ocean: bool,
    water: bool,
    temperature: f64,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Air {
    pub wind: [f64; 2],
    pub moisture: f64,
    pub marine: f64,
    pub rain: f64,
    pub lee: f64,
}

thread_local! {
    static NODES:Grid<Node>=Grid::new(16384);
    static AIR:Grid<Air>=Grid::new(8192);
}

impl Generator {
    fn air_node(&self, i: i64, j: i64) -> Node {
        NODES.with(|grid| {
            grid.get(self, i, j, || {
                let x = i.saturating_mul(STEP);
                let z = j.saturating_mul(STEP);
                let coast = self.shoreline(x, z);
                let ocean = coast.inland < 0.;
                let water = ocean
                    || self
                        .ranges(x, z)
                        .any(|p| p.near_river(x, z) && p.bank(x, z).distance < 64.);
                let height = if ocean {
                    0.
                } else {
                    coast.grade(self.relief(x, z, 0., coast.inland)).max(0.)
                };
                let pressure = |u, v| self.field(1280, u, v, 8192);
                let dx = pressure(x.saturating_sub(2048), z) - pressure(x.saturating_add(2048), z);
                let dz = pressure(x, z.saturating_sub(2048)) - pressure(x, z.saturating_add(2048));
                // Deflect the broad circulation around pressure centres. Coast
                // gradients turn the flow inland within the sea-breeze zone.
                let belt = (self.field(1281, x, z, 65536) - 0.5) * 6.;
                let breeze = |u, v| self.coast(u, v).inland.clamp(-1500., 1500.) / 3200.;
                let (a, b) = if coast.inland.abs() < 1800. {
                    (
                        breeze(x.saturating_add(512), z) - breeze(x.saturating_sub(512), z),
                        breeze(x, z.saturating_add(512)) - breeze(x, z.saturating_sub(512)),
                    )
                } else {
                    (0., 0.)
                };
                let sign = if self.wind == Wind::West { 1. } else { -1. };
                let wind = [
                    sign * (belt + dx * 2.6 - dz * 1.3 + a),
                    sign * ((self.field(1282, x, z, 41000) - 0.5) * 3.2 + dz * 2.6 + dx * 1.3 + b),
                ];
                Node {
                    wind,
                    height,
                    water,
                    ocean,
                    temperature: self.field(3, x, z, i64::from(self.scales.biome_m) * 4 / 3),
                }
            })
        })
    }

    fn trace(&self, i: i64, j: i64) -> Air {
        let mut path = [Node::default(); HOPS + 1];
        let (mut u, mut v) = (i, j);
        for (k, n) in path.iter_mut().enumerate() {
            *n = self.air_node(u, v);
            let [x, z] = n.wind;
            let stride = if k < 4 { 1. } else { 3. };
            let length = x.hypot(z);
            let (dx, dz) = if length < 0.001 {
                (1., 0.)
            } else {
                (x / length, z / length)
            };
            u = u.saturating_sub((dx * stride).round() as i64);
            v = v.saturating_sub((dz * stride).round() as i64);
        }
        Self::advect(&path)
    }

    // Integrate in wind order, from roughly 20 km upstream. Rain removes
    // vapour permanently along this trajectory; descent only warms the air.
    fn advect(path: &[Node; HOPS + 1]) -> Air {
        let mut air = Air {
            wind: path[0].wind,
            moisture: 0.48,
            ..Air::default()
        };
        let mut last = path[HOPS].height;
        for n in path.iter().rev() {
            let speed = n.wind[0].hypot(n.wind[1]).clamp(0.4, 3.);
            let rise = (n.height - last) / 1000.;
            last = n.height;
            air.marine = if n.ocean { 1. } else { air.marine * 0.86 };
            let evap = if n.ocean {
                0.78
            } else if n.water {
                0.22
            } else {
                0.025 + 0.02 * n.temperature
            };
            air.moisture += (1. - air.moisture) * evap;
            let capacity = (0.86 + 0.18 * n.temperature - n.height * 0.00031).clamp(0.2, 1.);
            let condensation = (air.moisture - capacity).max(0.)
                + air.moisture * (0.035 / speed + 0.38 * rise.max(0.));
            let loss = condensation.min(air.moisture);
            air.moisture -= loss;
            air.rain = air.rain * 0.45 + loss;
            air.lee = if n.water {
                0.
            } else {
                (air.lee * 0.78 - rise).clamp(0., 1.)
            };
        }
        air
    }

    pub(super) fn circulation(&self, x: i64, z: i64) -> Air {
        let (i, j) = (x.div_euclid(STEP), z.div_euclid(STEP));
        let (a, b) = (
            x.rem_euclid(STEP) as f64 / STEP as f64,
            z.rem_euclid(STEP) as f64 / STEP as f64,
        );
        let mut out = Air::default();
        AIR.with(|grid| {
            for (u, wx) in [(i, 1. - a), (i + 1, a)] {
                for (v, wz) in [(j, 1. - b), (j + 1, b)] {
                    let w = wx * wz;
                    if w == 0. {
                        continue;
                    }
                    let n = grid.get(self, u, v, || self.trace(u, v));
                    out.wind[0] += n.wind[0] * w;
                    out.wind[1] += n.wind[1] * w;
                    out.moisture += n.moisture * w;
                    out.rain += n.rain * w;
                    out.lee += n.lee * w;
                    out.marine += n.marine * w;
                }
            }
        });
        out
    }

    /// Spatial rain threshold for a package's weather cycle. Only the four
    /// long-term nodes change when crossing a grid line; no per-tick advection.
    pub fn rain_chance(&self, x: i64, z: i64, base: u8) -> u8 {
        if !self.wild || base == 0 || base >= 100 {
            return base;
        }
        let a = self.circulation(x, z);
        let wet = (a.moisture - 0.46) * 1.1 + a.rain * 2.4 - a.lee * 0.65;
        (f64::from(base) * (1. + wet.clamp(-0.9, 1.8)))
            .round()
            .clamp(0., 100.) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifting_removes_moisture_before_the_air_descends() {
        let mut path = [Node {
            wind: [1., 0.],
            temperature: 0.5,
            ..Node::default()
        }; HOPS + 1];
        let inland = Generator::advect(&path);
        for n in &mut path[4..] {
            n.ocean = true;
            n.water = true;
        }
        let plain = Generator::advect(&path);
        assert!(plain.moisture > inland.moisture && plain.marine > 0.5);
        path[0].height = 1700.;
        let ridge = Generator::advect(&path);
        path[1].height = 1700.;
        path[0].height = 0.;
        let lee = Generator::advect(&path);
        assert!(ridge.rain > plain.rain && ridge.rain > lee.rain);
        assert!(lee.moisture < plain.moisture && lee.lee > 0.9);
    }

    #[test]
    fn climate_survives_worker_order_eviction_and_wind_changes() {
        let g = Generator::new(42).with_wild(true);
        let reverse = g.with_wind(Wind::East);
        let points = [
            (-513, -512),
            (-512, -512),
            (-511, -512),
            (0, 0),
            (16843, 5046),
            (32000, 24000),
        ];
        let reference = points.map(|(x, z)| (g.column(x, z), g.rain_chance(x, z, 26)));
        let a = g.circulation(-512, -512);
        assert_eq!(a.wind.map(|n| -n), reverse.circulation(-512, -512).wind);
        assert_ne!(a.moisture, reverse.circulation(-512, -512).moisture);
        for (x, z) in points {
            assert_eq!(g.rain_chance(x, z, 100), 100);
            assert_eq!(g.rain_chance(x, z, 0), 0);
            assert_ne!(
                g.circulation(x, z),
                Generator::new(43).with_wild(true).circulation(x, z)
            );
        }
        let reload = Generator::restore(&g.manifest().unwrap()).unwrap();
        let worker = std::thread::spawn(move || {
            for i in (0..points.len()).rev() {
                let (x, z) = points[i];
                assert_eq!(
                    (reload.column(x, z), reload.rain_chance(x, z, 26)),
                    reference[i]
                );
            }
        });
        for x in 0..9000 {
            g.circulation(x * 512, 0);
        }
        assert_eq!(a, g.circulation(-512, -512));
        worker.join().unwrap();
        assert!(
            Generator::restore(
                &g.manifest()
                    .unwrap()
                    .replace("\"circulation\":1", "\"circulation\":0")
            )
            .is_err()
        );
    }
}
