#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
const LIT: u32 = 0xffdd60;

fn tint(rgb: u32) -> [f32; 3] {
    let [_, r, g, b] = rgb.to_be_bytes();
    [r, g, b].map(|channel| channel as f32 / 255.)
}

// CPU state outlives an individual renderer, including a failed device retry.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Island {
    pub(crate) blocks: Vec<Block>,
    lamps: Vec<usize>,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Island {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn illuminate(&mut self, lit: bool) {
        let color = tint(if lit { LIT } else { 0x243852 });
        for &i in &self.lamps {
            self.blocks[i][4..].copy_from_slice(&color);
        }
    }
}

pub type Block = [f32; 7];

impl Default for Island {
    fn default() -> Self {
        let mut lamps = Vec::new();
        let mut blocks = Vec::new();
        let mut add = |x: f32, y: f32, z: f32, size: f32, rgb: u32| {
            if rgb == LIT {
                lamps.push(blocks.len());
            }
            let [r, g, b] = tint(rgb);
            blocks.push([x, y, z, size, r, g, b]);
        };
        for x in -7i32..=7 {
            for z in -6i32..=6 {
                let noise = (x * 71 + z * 13 + x * z * 5).rem_euclid(17);
                let radius = x * x + z * z + z * z / 2 + noise / 2;
                if radius > 51 {
                    continue;
                }
                let bottom = -1 - (51 - radius) / 14 - noise % 2;
                for y in bottom..=0 {
                    let rgb = match y {
                        0 => [0x9ec451, 0xb6ca5b, 0x80b266][noise as usize % 3],
                        -1 => 0xa46349,
                        _ => [0x54445b, 0x725363, 0x635064][(noise + y).rem_euclid(3) as usize],
                    };
                    add(x as f32, y as f32, z as f32, 1., rgb);
                }
                if radius > 23 && noise < 4 {
                    add(
                        x as f32,
                        0.7,
                        z as f32,
                        0.4,
                        if noise == 0 { 0xf16732 } else { 0xffe187 },
                    );
                }
            }
        }
        for (x, z, h) in [
            (-4., 0., 6),
            (-3., 3., 4),
            (4., -2., 5),
            (-2., -3., 5),
            (4., 1., 3),
        ] {
            add(x, 1., z, 1., 0x784a43);
            for y in 2..=h {
                let extent = if y == h { 0 } else { 1 };
                for dx in -extent..=extent {
                    for dz in -extent..=extent {
                        if dx * dx + dz * dz > (h - y).min(2) {
                            continue;
                        }
                        let color =
                            [0x60a761, 0x338263, 0x186466, 0x174c55][(h - y).min(3) as usize];
                        add(x + dx as f32, y as f32, z + dz as f32, 1., color);
                    }
                }
            }
        }
        // Beacon, lantern room and stepped copper roof.
        for y in 1..=11 {
            let extent = match y {
                7 | 10 => 2,
                _ => 1,
            };
            for x in -extent..=extent {
                for z in -extent..=extent {
                    let color = match y {
                        1 | 2 if x == 0 && z == 1 => 0x583546,
                        3 | 4 | 11 => 0xe35137,
                        7 | 10 if x * x + z * z > 5 => continue,
                        7 | 10 => 0x863343,
                        8 | 9 if x * z != 0 => 0x50374b,
                        8 | 9 => LIT,
                        6 if x == 0 && z == 1 => 0x274655,
                        _ => 0xfff1ca,
                    };
                    add((x + 1) as f32, y as f32, (z - 1) as f32, 1., color);
                }
            }
        }
        add(1., 12., -1., 1., 0xffb553);
        Self { blocks, lamps }
    }
}

#[test]
fn toggling_lamps_restores_exact_block_data() {
    let mut world = Island::new();
    let before = world.blocks.clone();
    world.illuminate(false);
    assert_eq!(
        world
            .blocks
            .iter()
            .zip(&before)
            .filter(|(a, b)| a != b)
            .count(),
        10
    );
    world.illuminate(true);
    assert_eq!(world.blocks, before);
}

// A bounded surface preview until the first-person streaming window takes over.
// Keep positions relative to the spawn column for the orbit camera.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Island {
    pub fn spawn(seed: u64) -> Self {
        use craftverse_engine::terrain::{Generator, Material};
        let generator = Generator::new(seed);
        let (sx, sz) = (0..128)
            .map(|i| ((i % 16 - 8) * 256, (i / 16 - 4) * 256))
            .find(|&(x, z)| generator.column(x, z).water.is_none())
            .unwrap_or_default();
        let center = generator.column(sx, sz);
        let base = center.water.unwrap_or(center.height);
        let mut blocks = Vec::new();
        for x in -7..=7 {
            for z in -7..=7 {
                let column = generator.column(sx + x, sz + z);
                let top = (column.water.unwrap_or(column.height) - base).clamp(-4, 6);
                let surface = if column.water.is_some() {
                    0x409ac2
                } else {
                    match column.surface {
                        Material::Snow | Material::Ice => 0xe3edf9,
                        Material::Rock | Material::Gravel => 0x908e9a,
                        Material::Sand => 0xe3c381,
                        Material::RedStone => 0xb96541,
                        _ => 0x7fb956,
                    }
                };
                for y in -4..=top {
                    let color = if y == top {
                        surface
                    } else if y + 2 >= top {
                        0x985f48
                    } else {
                        0x605875
                    };
                    let [r, g, b] = tint(color);
                    blocks.push([x as f32, (y + 3) as f32, z as f32, 1., r, g, b]);
                }
            }
        }
        Self {
            blocks,
            lamps: Vec::new(),
        }
    }
}

#[test]
fn spawn_preview_uses_the_full_seed() {
    let a = Island::spawn(42);
    assert!(!a.blocks.is_empty());
    assert_eq!(a.blocks, Island::spawn(42).blocks);
    assert_ne!(a.blocks, Island::spawn(42 + (1 << 48)).blocks);
}
