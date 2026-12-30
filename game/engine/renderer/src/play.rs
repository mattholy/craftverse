//! Local session host. Collision and rendering read the same voxel snapshot.
use craftverse_engine::{
    coords::{Block, SIDE, Section},
    physics::{Aabb, Actor, Shape, Shapes, Space, UNIT},
    registry::{Registry, RuntimeId, StableId},
    terrain::{Generator, Material},
    world::{ChunkPos, SectionData, Voxel, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

const PALETTE: [(&str, u32); 11] = [
    ("grass", 0x86b956),
    ("rock", 0x80788a),
    ("soil", 0xa96847),
    ("sand", 0xeac887),
    ("snow", 0xe3edf9),
    ("cedar", 0x84503a),
    ("leaves", 0x328257),
    ("brick", 0xc65840),
    ("lamp", 0xffdc65),
    ("slate", 0x42516a),
    ("water", 0x397fae),
];
const WATER: usize = 10;
const HALF: i32 = 307;
fn body(feet: Block) -> Aabb {
    Aabb::new(
        feet,
        [512 - HALF, 0, 512 - HALF],
        [2 * HALF, 1843, 2 * HALF],
    )
    .unwrap()
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Play {
    world: World,
    generator: Generator,
    loaded: BTreeSet<ChunkPos>,
    ids: Vec<RuntimeId>,
    shapes: Shapes,
    actor: Actor,
    creative: bool,
    flying: bool,
    grounded: bool,
    vertical: i32,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new(seed: u64, creative: bool) -> Self {
        let generator = Generator::new(seed);
        let (x, z) = (0..128)
            .map(|i| ((i % 16 - 8) * 256 + 8, (i / 16 - 4) * 256 + 8))
            .find(|&(x, z)| generator.column(x, z).water.is_none())
            .unwrap_or((8, 8));
        let c = generator.column(x, z);
        let feet = Block([x, c.water.unwrap_or(c.height) + 1, z]);
        let names =
            PALETTE.map(|(name, _)| StableId::try_from(format!("craftverse:{name}")).unwrap());
        let ids = Registry::default().palette(&names).unwrap().1;
        let mut shapes = Shapes::default();
        shapes.bind(ids[WATER], Shape::Empty);
        let mut host = Self {
            generator,
            world: World::new(Default::default()),
            loaded: Default::default(),
            ids,
            shapes,
            actor: Actor {
                body: body(feet),
                eye_height: 1659,
                reach: 6.,
            },
            creative,
            flying: false,
            grounded: true,
            vertical: 0,
        };
        let ChunkPos(cx, cz) = feet.into();
        for dx in -1..=1 {
            for dz in -1..=1 {
                host.load(ChunkPos(cx + dx, cz + dz));
            }
        }
        host
    }
    pub fn eye(&self) -> Vec<f32> {
        let (base, offset) = self.actor.body.origin();
        [HALF, self.actor.eye_height, HALF]
            .into_iter()
            .enumerate()
            .map(|(i, d)| base.0[i] as f32 + (offset[i] + d) as f32 / UNIT as f32)
            .collect()
    }
    pub fn flying(&self) -> bool {
        self.flying
    }

    /// 60 Hz, in 1/1024 block units per step.
    pub fn step(
        &mut self,
        yaw: f32,
        right: f32,
        forward: f32,
        rise: bool,
        descend: bool,
        toggle: bool,
    ) {
        if toggle && self.creative {
            self.flying = !self.flying;
            self.vertical = 0;
        }
        let (base, _) = self.actor.body.origin();
        let wet = self
            .world
            .get(base)
            .ok()
            .flatten()
            .is_some_and(|v| v.id == self.ids[WATER]);
        self.vertical = if self.flying {
            (rise as i32 - descend as i32) * 160
        } else if wet {
            if rise { 68 } else { -24 }
        } else if rise && self.grounded {
            119
        } else {
            (self.vertical - 5).max(-640)
        };
        let speed = if self.flying {
            210.
        } else if wet {
            48.
        } else {
            78.
        };
        let scale = speed / right.hypot(forward).max(100.);
        let (s, c) = yaw.sin_cos();
        let delta = [
            ((forward * c - right * s) * scale).round() as i32,
            self.vertical,
            ((forward * s + right * c) * scale).round() as i32,
        ];
        if let Ok(next) = self.space().move_body(self.actor.body, delta, 0) {
            self.actor.body = next.body;
            self.grounded = next.grounded;
            if next.moved[1] != self.vertical {
                self.vertical = 0;
            }
        }
    }
}

impl Play {
    fn space(&self) -> Space<'_> {
        Space {
            world: &self.world,
            shapes: &self.shapes,
        }
    }
    fn voxel(&self, index: usize) -> Voxel {
        Voxel {
            id: self.ids[index],
            opaque: true,
            state: None,
        }
    }
    fn load(&mut self, pos: ChunkPos) {
        let mut sections = BTreeMap::<i64, SectionData>::new();
        for x in pos.0 * SIDE..(pos.0 + 1) * SIDE {
            for z in pos.1 * SIDE..(pos.1 + 1) * SIDE {
                let c = self.generator.column(x, z);
                let surface = match c.surface {
                    Material::Snow | Material::Ice => 4,
                    Material::Rock | Material::Gravel => 1,
                    Material::Sand => 3,
                    Material::RedStone => 7,
                    _ => 0,
                };
                for y in c.height - 10..=c.water.unwrap_or(c.height) {
                    let index = match c.height - y {
                        ..0 => WATER,
                        0 => surface,
                        1..=3 => 2,
                        _ => 1,
                    };
                    let (Section([_, sy, _]), local) = Block([x, y, z]).split();
                    sections
                        .entry(sy)
                        .or_default()
                        .set(local, Some(self.voxel(index)));
                }
            }
        }
        let ticket = self.world.request(pos).unwrap();
        self.world.begin_generation(&ticket).unwrap();
        self.world.load_sections(&ticket, 0, sections).unwrap();
        self.loaded.insert(pos);
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn blocks(&self) -> Vec<crate::island::Block> {
        let mut out = Vec::new();
        for &pos in &self.loaded {
            for (y, data) in self.world.chunk(pos).unwrap().sections() {
                for (local, v) in data.cells() {
                    let b = Section([pos.0, y, pos.1]).block(local).unwrap();
                    if !craftverse_engine::mesh::Face::ALL
                        .iter()
                        .any(|f| self.world.get(f.neighbor(b).unwrap()).ok() == Some(None))
                    {
                        continue;
                    }
                    let [x, y, z] = b.0.map(|a| a as f32 + 0.5);
                    let [_, r, g, b] = PALETTE[v.id.index() as usize]
                        .1
                        .to_be_bytes()
                        .map(|v| v as f32 / 255.);
                    out.push([x, y, z, 1., r, g, b]);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spawn_jump_flight_and_landing() {
        for seed in [42, u64::MAX] {
            let mut p = Play::new(seed, true);
            assert!(p.space().overlaps(p.actor.body).unwrap().is_empty());
            let start = p.eye();
            p.step(0., 0., 0., true, false, false);
            assert!(p.eye()[1] > start[1]);
            for i in 0..120 {
                p.step(0., 0., 0., true, false, i == 0);
            }
            assert!(p.eye()[1] > start[1] + 18.);
            for i in 0..160 {
                p.step(0., 0., 0., false, false, i == 0);
            }
            assert_eq!(p.eye(), start);
        }
    }
    #[test]
    fn wall_corner_and_water_edge() {
        let mut p = Play::new(42, false);
        let Block([x, y, z]) = p.actor.body.origin().0;
        p.actor.body = body(Block([x, y + 10, z]));
        for dx in 0..=3 {
            for dz in 0..=3 {
                p.world
                    .set(Block([x + dx, y + 9, z + dz]), Some(p.voxel(1)))
                    .unwrap();
                if dx == 3 || dz == 3 {
                    p.world
                        .set(Block([x + dx, y + 10, z + dz]), Some(p.voxel(1)))
                        .unwrap();
                }
            }
        }
        for _ in 0..90 {
            p.step(0., 100., 100., false, false, true);
        }
        assert!(!p.flying);
        let end = p.eye();
        assert!((end[0] - x as f32 - 2.7).abs() < 0.01 && (end[2] - z as f32 - 2.7).abs() < 0.01);
        p.world
            .set(Block([x + 2, y + 10, z + 2]), Some(p.voxel(WATER)))
            .unwrap();
        p.step(0., 0., 0., true, false, false);
        assert_eq!(p.vertical, 68);
    }
}
