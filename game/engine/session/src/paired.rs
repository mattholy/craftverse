//! Joined storage is two ordinary world inventories. State records the seam,
//! never a second copy of the contents or an independently saved link.
use super::*;
use craftverse_engine::{
    physics::{Parts, Shape},
    registry::StateRef,
};

fn seam(facing: &str, side: &str) -> Option<[i64; 3]> {
    let d = match side {
        "left" => 1,
        "right" => -1,
        _ => return None,
    };
    Some(match facing {
        "north" => [d, 0, 0],
        "east" => [0, 0, d],
        "south" => [-d, 0, 0],
        "west" => [0, 0, -d],
        _ => return None,
    })
}

pub(super) fn joined_shape(state: &StateRef, shape: Shape) -> Option<Shape> {
    let Some(offset) = seam(&state.properties["facing"], &state.properties["type"]) else {
        return Some(shape);
    };
    let Shape::Boxes(parts) = shape else {
        return None;
    };
    let mut part = parts.boxes()[0];
    for axis in [0, 2] {
        match offset[axis] {
            -1 => part[axis] = 0,
            1 => part[axis + 3] = 16,
            _ => (),
        }
    }
    Some(Shape::Boxes(Parts::checked(&[part])?))
}

fn neighbor(at: Block, facing: &str, side: &str) -> Option<Block> {
    let delta = seam(facing, side)?;
    Some(Block(std::array::from_fn(|i| at.0[i] + delta[i])))
}

impl Play {
    // Viewer's left first, regardless of which half was hit. Incomplete or
    // inconsistent pairs are unavailable, never exposed as single inventories.
    pub(super) fn storage_pair(&self, at: Block) -> Option<Option<[Block; 2]>> {
        let v = self.world.get(at).ok()??;
        let state = &self.materials.entries[v.id.index() as usize].state;
        if !self.rules.paired(&state.id) || state.properties["type"] == "single" {
            return Some(None);
        }
        let side = &state.properties["type"];
        let other = neighbor(at, &state.properties["facing"], side)?;
        if !self.loaded.contains(&other.into()) {
            return None;
        }
        let next = self.world.get(other).ok()??;
        let mate = &self.materials.entries[next.id.index() as usize].state;
        let first = side == "right";
        if state.id != mate.id
            || state.properties["facing"] != mate.properties["facing"]
            || mate.properties["type"] != if first { "left" } else { "right" }
        {
            return None;
        }
        Some(Some(if first { [at, other] } else { [other, at] }))
    }

    // The actor checks the neighbour's old state and commits its replacement
    // in the same transaction as the requested edit.
    pub(super) fn storage_rewrite(
        &self,
        action: &mut Action,
        yaw: f32,
        pitch: f32,
    ) -> Option<Option<(Block, Voxel, Voxel)>> {
        let (at, voxel) = match action {
            Action::Place(at, voxel) => (*at, voxel),
            Action::Dig(at) | Action::DigLeaving(at, _) => return self.split_storage(*at),
        };
        self.join_storage(at, voxel, yaw, pitch)
    }

    fn split_storage(&self, at: Block) -> Option<Option<(Block, Voxel, Voxel)>> {
        let Some(pair) = self.storage_pair(at)? else {
            return Some(None);
        };
        let other = pair.into_iter().find(|b| *b != at)?;
        let old = self.world.get(other).ok()??;
        let mut state = self.materials.entries[old.id.index() as usize]
            .state
            .clone();
        state.properties.insert("type".into(), "single".into());
        if pair
            .into_iter()
            .any(|b| self.port_at(b).is_none_or(|p| p.id != state.id))
        {
            return None;
        }
        Some(Some((other, old, self.materials.resolve(&state)?)))
    }

    fn join_storage(
        &self,
        at: Block,
        voxel: &mut Voxel,
        yaw: f32,
        pitch: f32,
    ) -> Option<Option<(Block, Voxel, Voxel)>> {
        let base = &self.materials.entries[voxel.id.index() as usize].state;
        if !self.rules.paired(&base.id) {
            return Some(None);
        }
        let mut facing = base.properties["facing"].as_str();
        let force = if self.input.secondary {
            let hit = self.pick(yaw, pitch)?;
            let v = self.world.get(hit.block).ok()??;
            let target = &self.materials.entries[v.id.index() as usize].state;
            if hit.normal[1] != 0 || target.id != base.id || target.properties["type"] != "single" {
                return Some(None);
            }
            let axis = &target.properties["facing"];
            if !["left", "right"]
                .iter()
                .any(|s| neighbor(at, axis, s) == Some(hit.block))
            {
                return Some(None);
            }
            facing = axis;
            Some(hit.block)
        } else {
            None
        };
        for (side, opposite) in [("left", "right"), ("right", "left")] {
            let other = neighbor(at, facing, side)?;
            if force.is_some_and(|b| other != b) || !self.loaded.contains(&other.into()) {
                continue;
            }
            let Some(old) = self.world.get(other).ok()? else {
                continue;
            };
            let mate = &self.materials.entries[old.id.index() as usize].state;
            if mate.id != base.id
                || mate.properties["type"] != "single"
                || mate.properties["facing"] != facing
            {
                continue;
            }
            // A generated single can be joined before its first use. Reserve
            // both ports up front so a full device table cannot strand a pair.
            match self.port_at(other) {
                Some(p) if p.id != mate.id => return None,
                None if !self.room_for_ports(2) => return None,
                _ => {}
            }
            let mut joined = mate.clone();
            joined.properties.insert("type".into(), side.into());
            *voxel = self.materials.resolve(&joined)?;
            joined.properties.insert("type".into(), opposite.into());
            return Some(Some((other, old, self.materials.resolve(&joined)?)));
        }
        Some(None)
    }
}
