//! Reproducible engine fixture. One logical step per rendered frame, independent of wall time.
use crate::{
    coords::{Block, Section},
    lighting::Lighting,
    mesh::{Quad, section_quads},
    registry::{BlockState, Brightness, Facing, Registry, StableId},
    world::{ChunkPos, SectionData, Voxel, World},
};
use std::collections::BTreeMap;

// The arch, lanterns and stone path share one real world section.
pub struct Courtyard {
    pub world: World,
    pub lights: Lighting,
    pub faces: Vec<Quad>,
    pub colors: BTreeMap<Block, u32>,
    edits: Vec<([i64; 3], bool)>,
}

pub const LAMP: u32 = 0xffdc73;
const HOME: Section = Section([0, 0, 0]);

impl Courtyard {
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
        let name = StableId::try_from("lab:block:garden".to_string()).unwrap();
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
        let generation = world.request(pos).unwrap();
        world.begin_generation(&generation).unwrap();
        world.load_sections(&generation, 0, [(0, data)]).unwrap();
        let lights = Lighting::rebuild(&world, [HOME]).unwrap();
        Self {
            world,
            lights,
            faces,
            colors,
            edits: Vec::with_capacity(FRAMES as usize),
        }
    }
}

pub const SEED: u64 = 42;
pub const VALLEY: [i64; 3] = [8271, 36, 4071];
pub const RADII: [u32; 4] = [0, 256, 512, 1024];
pub const FRAMES: u32 = 120;
pub const WARMUP_MS: u32 = 1500;

/// Local +Z points east, +X points north. Flight leaves the courtyard,
/// crosses section boundaries and returns exactly to the edit view.
pub fn camera(frame: u32) -> [f32; 3] {
    let t = frame.min(FRAMES - 1);
    let k = t.min(FRAMES - 1 - t) as f32 / ((FRAMES - 1) / 2) as f32;
    [7.5 + 32. * k, 8. + 128. * k, 24. - 480. * k]
}

impl Default for Courtyard {
    fn default() -> Self {
        Self::new()
    }
}

impl Courtyard {
    /// Build and dismantle a row of lantern posts, leaving the final row.
    pub fn advance(&mut self) -> Result<(), &'static str> {
        let pos = ChunkPos(0, 0);
        let n = self.world.revision(pos).ok_or("cv:section")?;
        if n >= u64::from(FRAMES) {
            return Err("cv:scene");
        }
        let index = (n % 48) as i64;
        let slot = index.min(47 - index);
        let block = Block([[3, 12, 5, 10][(slot / 6) as usize], 3 + slot % 6, 11]);
        let lamp = slot % 6 == 5;
        let cell = if index < 24 {
            self.world
                .get(if lamp {
                    Block([4, 4, 10])
                } else {
                    Block([5, 6, 5])
                })
                .map_err(|_| "cv:section")?
        } else {
            None
        };
        let commit = self.world.edit([(block, cell)]).map_err(|_| "cv:section")?;
        if commit.changes.len() != 1 {
            return Err("cv:scene");
        }
        if cell.is_some() {
            self.colors
                .insert(block, if lamp { LAMP } else { 0xb86344 });
        } else {
            self.colors.remove(&block);
        }
        self.lights
            .apply(&self.world, &commit)
            .map_err(|_| "cv:lighting")?;
        self.edits.push((block.0, cell.is_some()));
        Ok(())
    }

    /// Compare the actual state after timing ends, including air and both light channels.
    pub fn receipt(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    let block = Block([x, y, z]);
                    let light = self.lights.get(block).unwrap();
                    hash.update([light.sky, light.local]);
                    if let Some(cell) = self.world.get(block).unwrap() {
                        hash.update([1, cell.opaque as u8]);
                        hash.update(cell.id.index().to_le_bytes());
                        hash.update(self.colors[&block].to_le_bytes());
                        hash.update(cell.state.map_or([0, 0], |state| {
                            [1 + state.facing as u8, state.brightness.level()]
                        }));
                    } else {
                        hash.update([0]);
                    }
                }
            }
        }
        serde_json::json!({
            "seed":SEED,"origin":VALLEY,"version":crate::terrain::VERSION,
            "revision":self.world.revision(ChunkPos(0,0)), "edits":self.edits,
            "faces":self.faces.len(),"state":format!("{:x}",hash.finalize())
        })
        .to_string()
    }

    pub fn remesh(&mut self) {
        let chunk = self.world.chunk(ChunkPos(0, 0)).unwrap();
        self.faces = section_quads(HOME, chunk.sections().next().unwrap().1, |_| None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_route_and_reversible_edits() {
        assert_eq!(camera(0), camera(FRAMES - 1));
        assert_eq!(camera(59), [39.5, 136., -456.]);
        let gen42 = crate::terrain::Generator::new(SEED);
        assert_eq!(gen42.column(VALLEY[0], VALLEY[2]).height, VALLEY[1]);
        for frame in 0..FRAMES {
            let [x, y, z] = camera(frame);
            let [ox, _, oz] = camera(0);
            let c = gen42.column(
                VALLEY[0] + (z - oz).round() as i64,
                VALLEY[2] - (x - ox).round() as i64,
            );
            assert!(y > (c.water.unwrap_or(c.height) - VALLEY[1]) as f32 + 2.);
        }
        let mut scene = Courtyard::default();
        let start = scene.faces.clone();
        for n in 1..=FRAMES {
            scene.advance().unwrap();
            scene.remesh();
            assert_eq!(scene.world.revision(ChunkPos(0, 0)), Some(n.into()));
            assert_eq!(scene.faces == start, n % 48 == 0);
            if n % 24 == 0 {
                assert_eq!(
                    scene.lights,
                    Lighting::rebuild(&scene.world, [HOME]).unwrap()
                );
            }
        }
        assert!(scene.advance().is_err());
    }
}
