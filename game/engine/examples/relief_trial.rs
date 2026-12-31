//! An isolated overlay experiment. No live world or save reader selects it.
use craftverse_engine::terrain::{Channel, Generator};
use serde_json::json;

const SIDE: usize = 256;
const N: usize = SIDE * SIDE;

// Cubic Hermite span with zero end derivatives. Nested spans stay within
// their control values, including at the edge of a continental plate.
fn mix(t: f64, lo: f64, hi: f64) -> f64 {
    let t = t.clamp(0., 1.);
    lo + (hi - lo) * t * t * (3. - 2. * t)
}

fn field(g: Generator, key: u64, x: i64, z: i64, scale: i64) -> f64 {
    let axis = |x: i64| {
        (
            x.div_euclid(scale),
            x.rem_euclid(scale) as f64 / scale as f64,
        )
    };
    let (i, u) = axis(x);
    let (j, v) = axis(z);
    let node = |a, b| (g.draw(key, a, b) >> 32) as f64 / u32::MAX as f64 * 2. - 1.;
    let row = |b| mix(u, node(i, b), node(i + 1, b));
    mix(v, row(j), row(j + 1))
}

#[derive(Clone, Copy)]
struct Trial {
    g: Generator,
    overlay: bool,
}
impl Trial {
    fn column(self, x: i64, z: i64) -> (i64, bool) {
        let c = self.g.column(x, z);
        let wet = c.water.is_some();
        if !self.overlay || wet {
            return (c.height, wet);
        }
        let f = |key, scale| field(self.g, key, x, z, scale);
        let plate = (f(910, 8192) + 1.) * 0.5;
        let ridge = 1. - f(911, 1440).abs();
        let erosion = f(912, 680).abs() * 0.6 + f(913, 230).abs() * 0.3 + f(914, 83).abs() * 0.1;
        let gentle = mix(plate, 0., 16.);
        let folded = mix(ridge, gentle, mix(plate, 48., 310.));
        let offset = mix(erosion * 1.8, folded, gentle);
        let fade = mix((c.height - 40) as f64 / 240., 0., 1.);
        (c.height + (offset * fade).round() as i64, false)
    }

    fn sample(self) -> u64 {
        let mut hash = 0u64;
        for i in 0..N as i64 {
            let (h, wet) = self.column((i % 256 - 128) * 51, (i / 256 - 128) * 51);
            hash = hash
                .rotate_left(7)
                .wrapping_add((2 * h + i64::from(wet)) as u64);
        }
        hash
    }
    fn measure(self, seed: u64) -> serde_json::Value {
        let plan = (0..8).find_map(|i| self.g.range_plan(i, 0)).unwrap();
        let [x, z] = plan.summit;
        let h = |x, z| self.column(x, z).0;
        let mut up = 0;
        for ch in [Channel::Main, Channel::Tributary] {
            let mut last = i64::MAX;
            for v in plan.reach(ch) {
                let [a, b] = plan.river_point(ch, v).unwrap();
                let (now, wet) = self.column(a, b);
                up += usize::from(!wet || now > last);
                last = now;
            }
        }
        let rise = h(x, z) - h(x + 2900, z);
        let step = (0..2900)
            .map(|dx| h(x + dx, z).abs_diff(h(x + dx + 1, z)))
            .max()
            .unwrap();
        let mut seam = 0;
        for boundary in [-10240, 0, 10240] {
            for i in -128..=128 {
                seam = seam
                    .max(h(boundary - 1, i).abs_diff(h(boundary, i)))
                    .max(h(i, boundary - 1).abs_diff(h(i, boundary)));
            }
        }
        let (sx, sz) = (0..128)
            .map(|i| ((i % 16 - 8) * 256 + 8, (i / 16 - 4) * 256 + 8))
            .find(|&(x, z)| !self.column(x, z).1)
            .unwrap();
        let mut dry_plots = 0;
        for i in 0..256 {
            let mut low = i64::MAX;
            let mut high = i64::MIN;
            let mut dry = true;
            for j in 0..256 {
                let (y, wet) = self.column(
                    sx + (i % 16 - 8) * 16 + j % 16,
                    sz + (i / 16 - 8) * 16 + j / 16,
                );
                dry &= !wet;
                low = low.min(y);
                high = high.max(y);
            }
            dry_plots += usize::from(dry && high - low <= 3);
        }
        json!({"seed":seed,"summit":[x,z],"rise":rise,"maxStep":step,"seam":seam,"riverErrors":up,
            "origin":[sx,sz],"dryPlots":dry_plots,"sample":self.sample().to_string()})
    }
}
fn survey() -> String {
    let cases = ["baseline-v12", "folded-v1"].map(|name| {
        let rows = (42..52)
            .map(|seed| {
                Trial {
                    g: Generator::new(seed),
                    overlay: name == "folded-v1",
                }
                .measure(seed)
            })
            .collect::<Vec<_>>();
        json!({"name":name,"rows":rows,"stateBytes":size_of::<Trial>()})
    });
    serde_json::to_string(&cases).unwrap()
}
#[unsafe(no_mangle)]
pub extern "C" fn bench(mode: u32) -> u64 {
    Trial {
        g: Generator::new(42),
        overlay: mode != 0,
    }
    .sample()
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let results = survey();
    let timing = [0, 1].map(|mode| {
        let start = std::time::Instant::now();
        let result = bench(std::hint::black_box(mode));
        json!({"ns":start.elapsed().as_nanos()/N as u128,"digest":result.to_string()})
    });
    println!("{}", json!({"results":results,"timing":timing}));
}

#[cfg(target_arch = "wasm32")]
fn main() {}
#[cfg(target_arch = "wasm32")]
mod wasm {
    static DATA: std::sync::LazyLock<String> = std::sync::LazyLock::new(super::survey);
    #[unsafe(no_mangle)]
    pub extern "C" fn trace_ptr() -> *const u8 {
        DATA.as_ptr()
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn trace_len() -> usize {
        DATA.len()
    }
}
