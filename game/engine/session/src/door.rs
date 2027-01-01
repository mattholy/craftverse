//! A paired door has one lower anchor. Both cells always carry the same
//! state except for half, including while the power input is obstructed.
use super::*;
use craftverse_engine::{
    inventory::Stack,
    physics::Shape,
    registry::{Model, StateRef},
    world::Cell,
};

type Pair = [(Block, Voxel); 2];

impl Play {
    fn door_state(&self, at: Block) -> Option<&StateRef> {
        let v = self.world.get(at).ok()??;
        let state = &self.materials.entries[v.id.index() as usize].state;
        self.materials
            .doors
            .contains_key(&state.id)
            .then_some(state)
    }

    pub(super) fn door_pair(&self, at: Block) -> Option<Pair> {
        let mut state = self.door_state(at)?.clone();
        let lower = if state.properties["half"] == "upper" {
            Block(flow::around(at.0)[0])
        } else {
            at
        };
        let upper = Block(flow::around(lower.0)[5]);
        let mut read = |b, half: &str| {
            state.properties.insert("half".into(), half.into());
            let v = self.materials.resolve(&state)?;
            (self.world.get(b).ok()? == Some(v)).then_some((b, v))
        };
        Some([read(lower, "lower")?, read(upper, "upper")?])
    }

    pub(super) fn supported_door(&self, base: Block) -> Option<Option<[Block; 2]>> {
        let above = Block(flow::around(base.0)[5]);
        if self
            .door_state(above)
            .is_none_or(|s| s.properties["half"] != "lower")
        {
            return Some(None);
        }
        let [(lower, _), (upper, _)] = self.door_pair(above)?;
        Some(Some([lower, upper]))
    }

    pub(super) fn door_item(&self, lower: Block) -> Option<Stack> {
        let id = &self.door_state(lower)?.id;
        let (item, _) = self
            .materials
            .build
            .iter()
            .find(|(_, i)| self.materials.entries[*i].state.id == *id)?;
        Some(Stack {
            item: item.clone(),
            count: std::num::NonZeroU16::MIN,
            durability: None,
        })
    }

    pub(super) fn door_hinge(
        &self,
        at: Block,
        state: &StateRef,
        hit: Hit,
        yaw: f32,
        pitch: f32,
    ) -> &'static str {
        let [rx, rz] = match state.properties["facing"].as_str() {
            "north" => [1, 0],
            "east" => [0, 1],
            "south" => [-1, 0],
            _ => [0, -1],
        };
        let [x, y, z] = at.0;
        let weight = |d: i64| {
            let side = Block([x + rx * d, y, z + rz * d]);
            if self.door_state(side).is_some_and(|other| {
                other.properties["half"] == "lower"
                    && other.properties["facing"] == state.properties["facing"]
            }) {
                // Prefer an outer hinge even when the opposite wall is two blocks high.
                return -3;
            }
            [side, Block(flow::around(side.0)[5])]
                .into_iter()
                .filter(|&b| {
                    self.world
                        .get(b)
                        .ok()
                        .flatten()
                        .is_some_and(|v| self.shapes.shape(v) == Shape::Full)
                })
                .count() as i32
        };
        let balance = weight(1) - weight(-1);
        let eye = self.actor.camera().unwrap().relative(at);
        let dir = direction(yaw, pitch);
        let local = |i: usize| -f64::from(eye[i]) + hit.distance * dir[i] - 0.5;
        if balance > 0 || (balance == 0 && local(0) * rx as f64 + local(2) * rz as f64 > 0.) {
            "right"
        } else {
            "left"
        }
    }

    pub(super) fn occupied_by_actor(&self, area: Aabb) -> bool {
        self.player_intersects(area)
            || self
                .sim
                .cycles
                .get(&self.instance)
                .is_some_and(|t| t.mobs.iter().any(|m| m.body().intersects(area)))
    }

    fn door_clear(&self, at: Block, v: Voxel) -> bool {
        let parts = self.shapes.resolve(at, v, true, |_| None);
        !parts.bounds(at).any(|a| self.occupied_by_actor(a))
    }

    pub(super) fn place_door(&self, lower: Block, v: Voxel) -> Option<(Block, Cell)> {
        let around = flow::around(lower.0);
        let base = Block(around[0]);
        let upper = Block(around[5]);
        let floor = self.world.get(base).ok()??;
        let parts = self
            .shapes
            .resolve(base, floor, true, |b| self.world.get(b).ok().flatten());
        if !parts
            .boxes()
            .iter()
            .any(|&[x, _, z, r, t, s]| [x, z, r, t, s] == [0, 0, 16, 16, 16])
            || self.port_at(upper).is_some()
            || !self.door_clear(lower, v)
        {
            return None;
        }
        let mut state = self.materials.entries[v.id.index() as usize].state.clone();
        if state.properties["half"] != "lower" {
            return None;
        }
        state.properties.insert("half".into(), "upper".into());
        let top = self.materials.resolve(&state)?;
        self.door_clear(upper, top).then_some((upper, Some(top)))
    }

    pub(super) fn door_change(&self, at: Block, power: Option<bool>) -> Option<[(Block, Cell); 2]> {
        let state = self.door_state(at)?;
        let open = state.properties["open"] == "true";
        let powered = state.properties["powered"] == "true";
        let desired = match power {
            Some(on) if on != powered && state.properties["half"] == "lower" => on,
            None if self.materials.doors[&state.id] == Model::Door => !open,
            _ => return None,
        };
        let pair = self.door_pair(at)?;
        let change = |(b, v): (Block, Voxel)| {
            let mut next = self.materials.entries[v.id.index() as usize].state.clone();
            next.properties.insert("open".into(), desired.to_string());
            next.properties
                .insert("powered".into(), power.unwrap_or(powered).to_string());
            let result = self.materials.resolve(&next)?;
            (open == desired || self.door_clear(b, result)).then_some((b, Some(result)))
        };
        Some([change(pair[0])?, change(pair[1])?])
    }

    pub(super) fn toggle_door(&mut self, at: Block) -> bool {
        let Some(changes) = self.door_change(at, None) else {
            return false;
        };
        let Ok(commit) = self.world.edit(changes) else {
            return false;
        };
        self.record_commit(commit);
        true
    }
}
