//! The root game chooses the second liquid and the products of contact.
use super::*;
use craftverse_engine::{physics::Shape, registry::Model};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Contact {
    pub(super) other: StableId,
    pub(super) volume: u8,
    pub(super) interval: u64,
    source: StableId,
    stream: StableId,
    downward: StableId,
}

impl Contact {
    pub(crate) fn ids(&self) -> impl Iterator<Item = &StableId> {
        [&self.other, &self.source, &self.stream, &self.downward].into_iter()
    }

    pub(super) fn valid(&self) -> bool {
        (2..=16).contains(&self.volume) && (1..=600).contains(&self.interval)
    }

    pub(crate) fn valid_blocks(&self, registry: &Registry, primary: &StableId) -> bool {
        self.other != *primary
            && self.ids().skip(1).all(|id| id != &self.other)
            && self.ids().all(|id| {
                let Some(def) = registry
                    .block(id.as_str())
                    .and_then(|b| b.definition.as_ref())
                else {
                    return false;
                };
                def.model == Model::Cube
                    && def.fall_delay.is_none()
                    && if id == &self.other {
                        def.states().len() == 1 && def.collision == Shape::Empty
                    } else {
                        def.collision == Shape::Full && def.geometry(&def.initial) == Shape::Full
                    }
            })
    }
}

impl Play {
    pub(super) fn contact(&self) -> Option<&Contact> {
        self.game.fluid.as_ref()?.contact.as_ref()
    }

    // A solidification never displaces a player, guest or mob.
    pub(crate) fn solidify(&mut self, at: Block, index: usize) {
        let Ok(area) = Aabb::new(at, [0; 3], [UNIT; 3]) else {
            return;
        };
        if self.occupied_by_actor(area) {
            return;
        }
        let cell = Some(self.voxel(index));
        if let Ok(commit) = self.world.edit([(at, cell)]) {
            self.track_water(at, cell);
            self.record_commit(commit);
            self.ignite(at.0);
        }
    }

    // Return true even for a blocked reaction so this cell cannot also spread.
    pub(super) fn react_secondary(&mut self, at: Block, full: bool, flowing: bool) -> bool {
        let Some(c) = self.contact() else {
            return false;
        };
        let neighbours = around(at.0);
        let primary = |&pos: &[i64; 3]| self.block_name(pos) == Some(&self.game.layers.liquid);
        if neighbours[1..].iter().any(primary) {
            let result = if full { &c.source } else { &c.stream };
            self.solidify(at, self.materials.initial[result]);
            return true;
        }
        if flowing && primary(&neighbours[0]) {
            self.solidify(Block(neighbours[0]), self.materials.initial[&c.downward]);
            return true;
        }
        false
    }

    pub(crate) fn fluid_contact(&mut self, at: Block) {
        self.freeze_sides(at);
        let Some(c) = self.contact() else { return };
        let id = self.block_name(at.0);
        if id == Some(&c.other) {
            self.react_secondary(at, !self.partial_fluid(at), false);
        } else if id == Some(&self.game.layers.liquid) {
            let other = self.voxel(self.materials.initial[&c.other]);
            let full = c.volume;
            for pos in around(at.0) {
                let b = Block(pos);
                if self.world.get(b) != Ok(Some(other)) {
                    continue;
                }
                if pos[1] <= at.0[1] {
                    self.react_secondary(b, !self.partial_fluid(b), false);
                }
                // Natural liquid above water and temporarily occupied cells need
                // another turn on the secondary clock. Never upgrade a thin flow.
                if self.world.get(b) == Ok(Some(other)) {
                    let cells = &mut self
                        .sim
                        .cycles
                        .entry(self.instance.clone())
                        .or_default()
                        .secondary;
                    if cells.len() < 512 && !cells.iter().any(|v| v.0 == pos) {
                        cells.push((pos, full));
                        self.sim.dirty = true;
                    }
                }
            }
        }
    }
}
