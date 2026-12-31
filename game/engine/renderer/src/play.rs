//! Local session host. Collision and rendering read the same voxel snapshot.
use craftverse_engine::{
    coords::{Block, SIDE, Section},
    physics::{Aabb, Action, Actor, Hit, Shape, Shapes, Space, UNIT},
    registry::{BlockState, Facing, Registry, RuntimeId, StableId},
    terrain::{Generator, Material},
    world::{ChunkPos, SectionData, Voxel, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

mod checkpoint;
mod items;
mod landmarks;
#[cfg(test)]
mod legacy;
pub mod view;
mod window;
// TODO(CV-01): Replace prototype slots (including lamp and water) with world block definitions.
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
// TODO(CV-03): Move spawn, actor defaults and edit policy into the shared world session.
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
    rules: items::Rules,
    items: items::Items,
    light: craftverse_engine::lighting::Lighting,
    landscape: view::Landscape,
    home: ChunkPos,
    window: window::Window,
    world: World,
    generator: Generator,
    loaded: BTreeSet<ChunkPos>,
    dirty: BTreeSet<ChunkPos>,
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
    pub fn new(seed: u64, creative: bool) -> Self {
        Self::spawn(seed, creative, false)
    }
    pub fn spawn(seed: u64, creative: bool, peak: bool) -> Self {
        // TODO(CV-02): The legacy browser constructor selects the default pack until
        // the session host supplies the world selection and start profile.
        let (catalog, start) = craftverse_content::default_workshop();
        Self::with_workshop(seed, creative, peak, catalog, start).expect("invalid workshop start")
    }
}

impl Play {
    fn with_workshop(
        seed: u64,
        creative: bool,
        peak: bool,
        catalog: craftverse_engine::workshop::Workshop,
        start: &str,
    ) -> Option<Self> {
        let (rules, items) = items::Rules::open(catalog, start)?;
        let generator = Generator::new(seed);
        let (x, z) = (0..128)
            .map(|i| ((i % 16 - 8) * 256 + 8, (i / 16 - 4) * 256 + 8))
            .find(|&(x, z)| generator.column(x, z).water.is_none())
            .unwrap_or((8, 8));
        let [x, z] = if peak {
            (-4..=4)
                .flat_map(|i| (-4..=4).map(move |j| (i, j)))
                .find_map(|(i, j)| generator.range_plan(i, j))
                .map(|r| r.summit.map(|a| a.div_euclid(SIDE) * SIDE + 8))
                .unwrap_or([x, z])
        } else {
            [x, z]
        };
        let c = generator.column(x, z);
        let feet = Block([x, c.water.unwrap_or(c.height) + 1, z]);
        let names =
            PALETTE.map(|(name, _)| StableId::try_from(format!("craftverse:{name}")).unwrap());
        let ids = Registry::default().palette(&names).unwrap().1;
        let mut shapes = Shapes::default();
        shapes.bind(ids[WATER], Shape::Empty);
        let mut host = Self {
            rules,
            items,
            home: feet.into(),
            light: Default::default(),
            landscape: Default::default(),
            window: Default::default(),
            generator,
            world: World::new(Default::default()),
            loaded: Default::default(),
            dirty: Default::default(),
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
        host.stream();
        Some(host)
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn colors(&self) -> Vec<u32> {
        PALETTE[..WATER].iter().map(|(_, rgb)| *rgb).collect()
    }
    pub fn eye(&self) -> Vec<f32> {
        let (base, offset) = self.actor.body.origin();
        [HALF, self.actor.eye_height, HALF]
            .into_iter()
            .enumerate()
            .map(|(i, d)| base.0[i] as f32 + (offset[i] + d) as f32 / UNIT as f32)
            .collect()
    }
    pub fn target(&self, yaw: f32, pitch: f32) -> Vec<f32> {
        self.pick(yaw, pitch).map_or_else(Vec::new, |h| {
            h.block
                .0
                .into_iter()
                .chain(h.normal)
                .map(|n| n as f32)
                .collect()
        })
    }

    pub fn edit(&mut self, yaw: f32, pitch: f32, place: bool, index: usize) -> bool {
        if !self.creative || index >= WATER {
            return false;
        }
        let Some(hit) = self.pick(yaw, pitch) else {
            return false;
        };
        let [x, y, z] = hit.block.0;
        let action = if place {
            let facing = match hit.normal {
                [1, 0, 0] => Facing::East,
                [-1, 0, 0] => Facing::West,
                [0, 1, 0] => Facing::Up,
                [0, -1, 0] => Facing::Down,
                [0, 0, 1] => Facing::South,
                _ => Facing::North,
            };
            let mut v = self.voxel(index);
            v.state = Some(BlockState {
                facing,
                brightness: (if index == 8 { 15 } else { 0 }).try_into().unwrap(),
            });
            let next = Block(std::array::from_fn(|i| hit.block.0[i] + hit.normal[i]));
            Action::Place(next, v)
        } else {
            if y <= self.generator.column(x, z).height - 10 {
                return false;
            }
            Action::Dig(hit.block)
        };
        let Ok(commit) =
            self.actor
                .interact(&mut self.world, &self.shapes, direction(yaw, pitch), action)
        else {
            return false;
        };
        self.landscape.edited(&commit);
        self.light.apply(&self.world, &commit).unwrap();
        for &block in commit.changes.keys() {
            let s = block.split().0;
            if self
                .world
                .chunk(block.into())
                .unwrap()
                .sections()
                .any(|(y, _)| y == s.0[1])
            {
                self.light.activate(&self.world, s).unwrap();
            } else {
                self.light.deactivate(s);
            }
        }
        for (&block, change) in &commit.changes {
            self.dirty.insert(block.into());
            self.window
                .journal
                .entry(block.into())
                .or_default()
                .insert(block, change.after);
        }
        true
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
    ) -> bool {
        let previous = (self.actor.body, self.vertical, self.grounded, self.flying);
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
        self.rules.processor().step(&mut self.items.workshop.kiln)
            || previous != (self.actor.body, self.vertical, self.grounded, self.flying)
    }
}

fn direction(yaw: f32, pitch: f32) -> [f64; 3] {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    [cy * cp, sp, sy * cp].map(f64::from)
}
impl Play {
    fn pick(&self, yaw: f32, pitch: f32) -> Option<Hit> {
        self.space()
            .raycast(
                self.actor.camera().ok()?,
                direction(yaw, pitch),
                self.actor.reach,
            )
            .ok()
            .flatten()
    }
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

    #[test]
    fn placement_uses_the_selected_face_across_a_negative_seam() {
        let mut p = Play::new(42, true);
        let Block([x, y, z]) = p.actor.body.origin().0;
        while p.stream() {}
        let edge = x + 8;
        let y = y + 20;
        let wall = Block([edge, y, z]);
        p.world.set(wall, Some(p.voxel(1))).unwrap();
        p.actor.body = body(Block([edge - 3, y - 1, z]));
        assert_eq!(p.pick(0., 0.).unwrap().block, wall);
        for x in [edge - 1, edge - 2] {
            assert!(p.edit(0., 0., true, 7));
            let hit = p.pick(0., 0.).unwrap();
            assert_eq!(hit.block, Block([x, y, z]));
            assert_eq!(
                p.world
                    .get(hit.block)
                    .unwrap()
                    .unwrap()
                    .state
                    .unwrap()
                    .facing,
                Facing::West
            );
        }
        assert!(!p.edit(0., 0., true, 7));
        assert!(p.edit(0., 0., false, 7));
        assert!(p.edit(0., 0., false, 7));
        assert_eq!(p.pick(0., 0.).unwrap().block, wall);
    }
}
