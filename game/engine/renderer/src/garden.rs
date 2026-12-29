use crate::lighting::Shading;
use craftverse_engine::{
    coords::{Block, Section},
    lighting::Lighting,
    mesh::{Face, Quad, section_quads},
    registry::{BlockState, Brightness, Facing, Registry, StableId},
    world::{ChunkPos, SectionData, Voxel, World},
};
use std::collections::BTreeMap;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

// The arch, lanterns and stone path share one real world section.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Garden {
    world: World,
    lights: Lighting,
    faces: Vec<Quad>,
    colors: BTreeMap<Block, u32>,
}

const LAMP: u32 = 0xffdc73;
const HOME: Section = Section([0, 0, 0]);
pub type Instance = [f32; 11];

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Garden {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Self {
        let mut colors = BTreeMap::new();
        let mut put = |x, y, z, rgb| {
            colors.insert(Block([x, y, z]), rgb);
        };
        for x in 1i64..=14 {
            for z in 2i64..=13 {
                let d = (2 * x - 15).pow(2) + (2 * z - 15).pow(2);
                if d > 190 {
                    continue;
                }
                let variant = ((x * 13 + z * 7 + x * z) % 3) as usize;
                for y in (d / 85)..=2 {
                    let color = match y {
                        2 if (6..=9).contains(&x) => [0xb8aa93, 0xc9c0a9, 0xa3998c][variant],
                        2 => [0x78a654, 0x90bc59, 0x6f9852][variant],
                        1 => 0x875342,
                        _ => 0x534255,
                    };
                    put(x, y, z, color);
                }
            }
        }
        for x in [5, 10] {
            for y in 3..=8 {
                for z in 5..=6 {
                    put(x, y, z, if y % 3 == 0 { 0x596178 } else { 0x9696a1 });
                }
            }
            for z in 4..=7 {
                put(x, 3, z, 0x687082);
            }
        }
        for x in 3i64..=12 {
            for z in 4..=7 {
                put(x, 9, z, 0x33716c);
                if (4..=11).contains(&x) {
                    put(x, 10, z, 0x50a08e);
                }
            }
            if (5..=10).contains(&x) {
                put(x, 8, 6, 0xd48a50);
            }
        }
        for (x, z) in [(4, 10), (11, 10), (7, 6), (8, 6)] {
            let y = if z == 6 { 7 } else { 4 };
            if y == 4 {
                put(x, 3, z, 0x6c5c5a);
                put(x, 5, z, 0x387871);
            }
            put(x, y, z, LAMP);
        }
        for (x, z, h) in [(2, 6, 6), (12, 4, 7), (13, 8, 5)] {
            for y in 3..h {
                put(x, y, z, 0x854942);
            }
            for dx in -1i64..=1 {
                for dz in -1i64..=1 {
                    put(x + dx, h, z + dz, 0x236752);
                    if dx.abs() + dz.abs() < 2 {
                        put(x + dx, h + 1, z + dz, 0x489252);
                    }
                }
            }
            put(x, h + 2, z, 0x74aa51);
        }
        let name = StableId::try_from("lab:garden".to_string()).unwrap();
        let (_, ids) = Registry::default().palette(&[name]).unwrap();
        let mut data = SectionData::default();
        for (&block, &color) in &colors {
            let state = (color == LAMP).then_some(BlockState {
                facing: Facing::Up,
                brightness: Brightness::try_from(15).unwrap(),
            });
            data.set(
                block.split().1,
                Some(Voxel {
                    id: ids[0],
                    state,
                    opaque: true,
                }),
            );
        }
        let faces = section_quads(HOME, &data, |_| None);
        let mut world = World::default();
        let pos = ChunkPos(0, 0);
        world.request(pos).unwrap();
        world.begin_generation(pos).unwrap();
        world.load_sections(pos, 0, [(0, data)]).unwrap();
        let lights = Lighting::rebuild(&world, [HOME]).unwrap();
        Self {
            world,
            lights,
            faces,
            colors,
        }
    }
}

impl Garden {
    pub fn instances(&self, shading: Shading) -> Vec<Instance> {
        self.faces
            .iter()
            .map(|q| {
                let [x, y, z] = q.block.0.map(|n| n as f32);
                let color = self.colors[&q.block];
                let [_, r, g, b] = color.to_be_bytes();
                let base = [r, g, b].map(|n| f32::from(n) / 255.);
                let [r, g, b] = if color == LAMP {
                    base
                } else {
                    shading.tint(&self.lights, q.block, q.face, base)
                };
                let [a, b1, c, d] = if color == LAMP {
                    [1.; 4]
                } else {
                    shading.corners(&self.world, q.block, q.face)
                };
                let face = Face::ALL.iter().position(|&f| f == q.face).unwrap();
                [x, y, z, face as f32, r, g, b, a, b1, c, d]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shading_is_repeatable_and_leaves_voxels_and_light_unchanged() {
        let garden = Garden::new();
        let noon = Shading {
            minute: 720,
            daylight_cycle: true,
            ambient_occlusion: true,
        };
        let night = Shading { minute: 0, ..noon };
        let plain = Shading {
            ambient_occlusion: false,
            ..noon
        };
        let day = garden.instances(noon);
        let dark = garden.instances(night);
        assert_ne!(day, dark);
        assert_eq!(
            dark,
            garden.instances(Shading {
                minute: 1440,
                ..night
            })
        );
        assert_eq!(
            day,
            garden.instances(Shading {
                daylight_cycle: false,
                ..night
            })
        );
        assert_ne!(day, garden.instances(plain));
        assert!(
            garden
                .instances(plain)
                .iter()
                .all(|row| row[7..] == [1.; 4])
        );
        assert_eq!(
            noon.corners(&garden.world, Block([6, 2, 5]), Face::PosY),
            [0.63, 1., 0.63, 1.]
        );
        assert_eq!(day, garden.instances(noon));
        assert_eq!(garden.world.revision(ChunkPos(0, 0)), Some(0));
        assert_eq!(
            garden.lights,
            Lighting::rebuild(&garden.world, [HOME]).unwrap()
        );
    }
}
