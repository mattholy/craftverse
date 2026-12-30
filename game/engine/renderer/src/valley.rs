//! Static westward view. Depth bands share a lattice across the entire row.
//! A tile is 256 m square. Only the forward wedge swept by the route is built.
use crate::garden::Instance;
use craftverse_engine::{
    benchmark::{RADII, SEED, VALLEY, camera},
    terrain::{Generator, Material},
};

const TILE: i64 = 256;

#[derive(Default)]
pub struct Valley {
    pub patches: Vec<Instance>,
    pub planned: u32,
    pub ready: u32,
    pub reach: u32,
}

fn step(depth: i64, lod: bool) -> i64 {
    match depth {
        0..256 => 8,
        256..1024 => 16,
        _ if !lod => 16,
        1024..4096 => 64,
        _ => 128,
    }
}

fn sample(generator: &Generator, lateral: i64, depth: i64) -> (f32, [f32; 3]) {
    let c = generator.column(VALLEY[0] - depth, VALLEY[2] - lateral);
    let h = c.water.unwrap_or(c.height);
    let tint = if c.water.is_some() {
        [0.15, 0.52, 0.65]
    } else if c.surface == Material::Snow {
        [0.94, 0.96, 1.]
    } else if h > 1050 {
        [0.48, 0.48, 0.55]
    } else if h > 500 {
        [0.22, 0.43, 0.39]
    } else {
        [0.47, 0.65, 0.34]
    };
    // The lab section replaces the ground at the camera. Blend into the sampled valley.
    let blend = ((depth.max(lateral.abs()) - 24) as f32 / 48.).clamp(0., 1.);
    (((h - VALLEY[1]) as f32) * blend + 1., tint)
}

impl Valley {
    pub fn build(radius: u32, lod: bool) -> Result<Self, &'static str> {
        if !RADII.contains(&radius) || (!lod && radius > 256) {
            return Err("cv:budget");
        }
        let generator = Generator::new(SEED);
        let mut mesh = Self::default();
        let [x, _, z] = camera(0);
        // A shorter view still draws the first band under the courtyard.
        let extent = (i64::from(radius) * 16).max(TILE);
        for depth in (0..extent).step_by(TILE as usize) {
            let pitch = step(depth, lod);
            let n = TILE / pitch;
            // At later poses the flight moves forward faster than it moves sideways.
            // Therefore the first pose contains the union of horizontal footprints.
            let half = ((depth + TILE) * 32 + 27 * TILE - 1) / (27 * TILE);
            for tile in -half..half {
                mesh.planned += 1;
                let first = mesh.patches.len();
                let mut grid = Vec::new();
                for row in 0..=n {
                    let d = depth + row * pitch;
                    let next = step(d, lod);
                    for col in 0..=n {
                        let u = tile * TILE + col * pitch;
                        let (mut y, tint) = sample(&generator, u, d);
                        // Snap the fine edge to the coarser linear segment.
                        let r = u.rem_euclid(next);
                        if r != 0 {
                            let a = sample(&generator, u - r, d).0;
                            let b = sample(&generator, u - r + next, d).0;
                            y = a + (b - a) * r as f32 / next as f32;
                        }
                        grid.push((y, tint));
                    }
                }
                for row in 0..n {
                    for col in 0..n {
                        let at = |i, j| grid[((row + j) * (n + 1) + col + i) as usize];
                        let (a, color) = at(0, 0);
                        let b = at(1, 0).0;
                        let c = at(0, 1).0;
                        let d = at(1, 1).0;
                        let shade =
                            (0.94 + 0.32 * (a - b) / pitch as f32 + 0.14 * (c - a) / pitch as f32)
                                .clamp(0.58, 1.12);
                        let [r, g, blue] = color.map(|v| v * shade);
                        mesh.patches.push([
                            x + (tile * TILE + col * pitch) as f32,
                            0.,
                            z - (depth + row * pitch) as f32,
                            -(pitch as f32),
                            r,
                            g,
                            blue,
                            a,
                            b,
                            c,
                            d,
                        ]);
                    }
                }
                if mesh.patches.len() - first == (n * n) as usize {
                    mesh.ready += 1;
                    mesh.reach = (depth + TILE) as u32;
                }
            }
        }
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coverage_and_stitching() {
        assert!(Valley::build(257, true).is_err());
        assert!(Valley::build(1024, false).is_err());
        let near = Valley::build(0, true).unwrap();
        assert_eq!((near.planned, near.ready, near.reach), (4, 4, 256));
        assert_eq!(near.patches.len(), 4096);
        let horizon = Valley::build(256, true).unwrap();
        assert_eq!(horizon.planned, horizon.ready);
        assert_eq!(horizon.reach, 4096);
        let [x, _, z] = camera(0);
        let find = |u: f32, d: f32| {
            horizon
                .patches
                .iter()
                .find(|p| p[0] == x + u && p[2] == z - d)
                .unwrap()
        };
        for u in [-64., 0., 64.] {
            let coarse = find(u, 1024.);
            for i in 0..4 {
                let fine = find(u + 16. * i as f32, 1008.);
                assert_eq!(fine[9], coarse[7] + (coarse[8] - coarse[7]) * i as f32 / 4.);
            }
        }
        assert!(find(-960., 2880.)[7] > 1600.);
    }
}
