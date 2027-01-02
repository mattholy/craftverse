//! A waiting block still belongs to the terrain. Once removed, its saved
//! state belongs to the simulation until one placement or item drop commits.
use super::*;
use craftverse_engine::{inventory::Stack, registry::StateRef, world::Commit};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const LIMIT: usize = 256;

pub(super) struct Rule {
    delay: u8,
    item: StableId,
    tip: bool,
}

impl Rule {
    pub fn bind(id: &StableId, delay: u8, game: &Game, rules: &items::Rules) -> Option<Self> {
        if rules.catalog.block_use(id).is_some()
            || game.layers.liquid == *id
            || game.gate.as_ref() == Some(id)
            || game.circuit.iter().flat_map(|c| c.ids()).any(|v| v == id)
            || game.fire.iter().flat_map(|f| f.ids()).any(|v| v == id)
            || game
                .crop
                .as_ref()
                .is_some_and(|c| [&c.plant, &c.soil, &c.water].contains(&id))
        {
            return None;
        }
        let mut items = rules.catalog.items().filter(|item| {
            item.id.package() == id.package() && item.places.as_ref().is_some_and(|s| s.id == *id)
        });
        let item = items.next()?;
        if items.next().is_some() || item.durability.is_some() {
            return None;
        }
        Some(Self {
            delay,
            item: item.id.clone(),
            tip: rules.catalog.reaction(id).is_some_and(|r| r.tip.is_some()),
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Falls {
    waiting: VecDeque<([i64; 3], u8)>,
    pub moving: Vec<Falling>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Falling {
    pub at: [i64; 3],
    state: StateRef,
    height: i32,
    velocity: Velocity,
}

impl Falling {
    pub fn visual(&self, p: &Play) -> ([f32; 3], u64) {
        let mut min = self.at.map(|n| n as f32);
        min[1] += self.height as f32 / UNIT as f32;
        let voxel = p.materials.resolve(&self.state).unwrap();
        (min, p.materials.entries[voxel.id.index() as usize].render())
    }
}

fn below([x, y, z]: [i64; 3]) -> Block {
    Block([x, y - 1, z])
}

impl Play {
    pub(super) fn valid_falls(&self, sim: &climate::Simulation) -> bool {
        sim.falls.iter().all(|(id, falls)| {
            let mut waiting = BTreeSet::new();
            let mut moving = BTreeSet::new();
            !(falls.waiting.is_empty() && falls.moving.is_empty())
                && !self.materials.falling.is_empty()
                && falls
                    .waiting
                    .iter()
                    .all(|&(at, delay)| delay > 0 && self.valid_at(id, at) && waiting.insert(at))
                && falls.moving.len() <= LIMIT
                && falls.moving.iter().all(|f| {
                    let [x, y, z] = f.velocity.raw;
                    let [rx, _, rz] = f.velocity.remainder;
                    self.valid_at(id, f.at)
                        && moving.insert(f.at)
                        && self.materials.falling.contains_key(&f.state.id)
                        && self.materials.resolve(&f.state).is_some()
                        && (0..UNIT).contains(&f.height)
                        && f.velocity.valid()
                        && [x, z, rx, rz] == [0; 4]
                        && y <= 0
                })
        })
    }

    // Unknown terrain is never air. Liquids slow the descent but cannot
    // support a block. Leave them intact until the final landing edit.
    fn fall_space(&self, at: Block) -> bool {
        match self.world.get(at) {
            Ok(None) => true,
            Ok(Some(v)) => {
                let e = &self.materials.entries[v.id.index() as usize];
                e.environment.liquid.is_some()
                    && self.port_at(at).is_none()
                    && self.rules.catalog.block_use(&e.state.id).is_none()
            }
            Err(_) => false,
        }
    }

    fn can_fall(&self, [x, y, z]: [i64; 3], rule: &Rule) -> bool {
        self.fall_space(Block([x, y - 1, z]))
            && (!rule.tip || self.fall_space(Block([x, y + 1, z])))
    }
    pub(super) fn schedule_falls(&mut self, commit: &Commit) {
        if self.materials.falling.is_empty() {
            return;
        }
        // A block replaced before takeoff must never inherit the old timer.
        if let Some(falls) = self.sim.falls.get_mut(&self.instance) {
            let count = falls.waiting.len();
            falls.waiting.retain(|&(at, _)| {
                !commit.changes.contains_key(&Block(at))
                    && !commit.changes.contains_key(&below(at))
                    && !(commit
                        .changes
                        .contains_key(&Block([at[0], at[1] + 1, at[2]]))
                        && self.world.get(Block(at)).ok().flatten().is_some_and(|v| {
                            self.materials
                                .falling
                                .get(&self.materials.entries[v.id.index() as usize].state.id)
                                .is_some_and(|r| r.tip)
                        }))
            });
            self.sim.dirty |= count != falls.waiting.len();
            if falls.waiting.is_empty() && falls.moving.is_empty() {
                self.sim.falls.remove(&self.instance);
            }
        }
        for &Block([x, y, z]) in commit.changes.keys() {
            for at in [[x, y, z], [x, y + 1, z], [x, y - 1, z]] {
                let Some(rule) = self
                    .block_name(at)
                    .and_then(|id| self.materials.falling.get(id))
                else {
                    continue;
                };
                if (at[1] < y && !rule.tip) || !self.can_fall(at, rule) {
                    continue;
                }
                let queue = &mut self
                    .sim
                    .falls
                    .entry(self.instance.clone())
                    .or_default()
                    .waiting;
                if !queue.iter().any(|(pos, _)| *pos == at) {
                    queue.push_back((at, rule.delay));
                    self.sim.dirty = true;
                    if self.game.climate.is_some() {
                        self.sim.cycles.entry(self.instance.clone()).or_default();
                    }
                }
            }
        }
    }

    pub(super) fn advance_falls(&mut self) -> bool {
        let Some(mut falls) = self.sim.falls.remove(&self.instance) else {
            return false;
        };
        let mut changed = false;
        // Resolve the lower block first, so a column can settle in order.
        falls.moving.sort_by_key(|f| f.at[1]);
        let mut columns = BTreeMap::new();
        falls.moving.retain_mut(|f| {
            let [x, y, z] = f.at;
            if !self.loaded.contains(&Block(f.at).into()) {
                return true;
            }
            changed = true;
            let floor = columns
                .get(&(x, z))
                .and_then(|&(level, offset)| (level == y - 1).then_some(offset));
            if self.descend(f, floor) {
                return false;
            }
            columns.insert((x, z), (f.at[1], f.height));
            true
        });

        let checks = falls.waiting.len().min(LIMIT);
        for _ in 0..checks {
            let (at, wait) = falls.waiting.pop_front().unwrap();
            let block = Block(at);
            if !self.loaded.contains(&block.into()) {
                falls.waiting.push_back((at, wait));
                continue;
            }
            changed = true;
            let Ok(Some(voxel)) = self.world.get(block) else {
                continue;
            };
            let state = &self.materials.entries[voxel.id.index() as usize].state;
            if !self
                .materials
                .falling
                .get(&state.id)
                .is_some_and(|r| self.can_fall(at, r))
            {
                continue;
            }
            if wait > 1 {
                falls.waiting.push_back((at, wait - 1));
                continue;
            }
            let state = state.clone();
            if falls.moving.len() >= LIMIT
                || falls.moving.iter().any(|f| f.at == at)
                || self.remove_with_attachments(&[block]).is_none()
            {
                falls.waiting.push_back((at, 1));
                continue;
            }
            falls.moving.push(Falling {
                at,
                state,
                height: 0,
                velocity: Velocity::default(),
            });
        }

        // Removing a support may have scheduled the next block up. It gets
        // its own full delay, starting on the following simulation step.
        if let Some(new) = self.sim.falls.remove(&self.instance) {
            for (at, delay) in new.waiting {
                if !falls.waiting.iter().any(|(pos, _)| *pos == at) {
                    falls.waiting.push_back((at, delay));
                }
            }
        }
        if !falls.waiting.is_empty() || !falls.moving.is_empty() {
            self.sim.falls.insert(self.instance.clone(), falls);
        }
        self.sim.dirty |= changed;
        changed
    }

    fn drop_block_item(&mut self, at: Block, item: StableId) -> bool {
        let mut slot = Some(Stack {
            item,
            count: std::num::NonZeroU16::MIN,
            durability: None,
        });
        self.sim.return_drops(
            &self.instance,
            at,
            std::iter::once(&mut slot),
            self.game.climate.is_some(),
        )
    }

    // Return true only when the moving state has transferred ownership.
    fn descend(&mut self, f: &mut Falling, moving_floor: Option<i32>) -> bool {
        let at = Block(f.at);
        let down = below(f.at);
        let item = &self.materials.falling[&f.state.id].item;
        if !self.fall_space(at) {
            return self.drop_block_item(at, item.clone());
        }
        let mut forces = self.environment(at).forces(&self.game.physics, false);
        forces.buoyancy = 0.;
        let velocity = f.velocity.advance(forces, [0.; 3]);
        let step = velocity.delta();
        let height = f.height + step[1];
        if let Some(floor) = moving_floor
            && height < floor
        {
            f.height = floor;
            f.velocity = Velocity::default();
            return false;
        }
        if height >= 0 || self.fall_space(down) {
            f.velocity = velocity.after_motion(step, false);
            f.height = height.rem_euclid(UNIT);
            if height < 0 {
                f.at = down.0;
            }
            return false;
        }
        let Ok(Some(support)) = self.world.get(down) else {
            return self.drop_block_item(at, item.clone());
        };
        let area = Aabb::new(at, [0; 3], [UNIT; 3]).unwrap();
        if self.materials.falling[&f.state.id].tip {
            if !self.drop_block_item(at, item.clone()) {
                return false;
            }
            if !self.creative && self.actor.body.intersects(area) {
                self.hurt(4);
            }
            return true;
        }
        let covered = self.covered_surface(support);
        let parts = self
            .shapes
            .resolve(down, covered.unwrap_or(support), true, |b| {
                self.world.get(b).ok().flatten()
            });
        if !parts.boxes().iter().any(|part| part[4] == 16)
            || self.occupied_by_actor(area)
            || (covered.is_some()
                && self.occupied_by_actor(Aabb::new(down, [0; 3], [UNIT; 3]).unwrap()))
        {
            return self.drop_block_item(at, item.clone());
        }
        let cell = self.materials.resolve(&f.state);
        let updates = std::iter::once((at, cell)).chain(covered.map(|new| (down, Some(new))));
        let Ok(commit) = self.world.edit(updates) else {
            return false;
        };
        self.track_water(at, cell);
        self.record_commit(commit);
        true
    }
}
