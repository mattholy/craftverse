// One instance per block: center, edge length and sRGB tint.
pub type Block = [f32; 7];

pub fn island() -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut add = |x: f32, y: f32, z: f32, size: f32, rgb: u32| {
        let [_, r, g, b] = rgb.to_be_bytes();
        blocks.push([
            x,
            y,
            z,
            size,
            r as f32 / 255.,
            g as f32 / 255.,
            b as f32 / 255.,
        ]);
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
                    let color = [0x60a761, 0x338263, 0x186466, 0x174c55][(h - y).min(3) as usize];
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
                    8 | 9 => 0xffdd60,
                    6 if x == 0 && z == 1 => 0x274655,
                    _ => 0xfff1ca,
                };
                add((x + 1) as f32, y as f32, (z - 1) as f32, 1., color);
            }
        }
    }
    add(1., 12., -1., 1., 0xffb553);
    blocks
}
