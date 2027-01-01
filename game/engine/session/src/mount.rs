//! One item places a standing model or a wall variant. The saved state
//! identifies the support, so there is no independent attachment journal.
use super::*;
use craftverse_engine::{inventory::Stack, physics::Shape, registry::StateRef};

#[derive(Default)]
pub(super) struct Mounts {
    pub walls: BTreeMap<StableId, StableId>,
    items: BTreeMap<StableId, StableId>,
}

impl Mounts {
    pub fn bind(
        &mut self,
        game: &Game,
        rules: &items::Rules,
        entries: &[materials::Entry],
        build: &[(StableId, usize)],
    ) -> Option<()> {
        for (base, wall) in &self.walls {
            for id in [base, wall] {
                if game.block_references().any(|other| other == id)
                    || rules.catalog.block_use(id).is_some()
                    || rules.catalog.transform_blocks().any(|other| other == id)
                {
                    return None;
                }
            }
            let mut items = build.iter().filter(|(_, i)| {
                let id = &entries[*i].state.id;
                id == base || id == wall
            });
            let (item, i) = items.next()?;
            if &entries[*i].state.id != base
                || items.next().is_some()
                || rules.catalog.item(item.as_str())?.durability.is_some()
            {
                return None;
            }
            self.items.insert(base.clone(), item.clone());
            self.items.insert(wall.clone(), item.clone());
        }
        Some(())
    }

    pub fn contains(&self, id: &StableId) -> bool {
        self.items.contains_key(id)
    }
    pub fn recovery(&self, id: &StableId) -> Option<Stack> {
        Some(Stack {
            item: self.items.get(id)?.clone(),
            count: std::num::NonZeroU16::MIN,
            durability: None,
        })
    }
}

fn outward(face: Facing) -> [i64; 3] {
    match face {
        Facing::East => [1, 0, 0],
        Facing::West => [-1, 0, 0],
        Facing::North => [0, 0, -1],
        Facing::South => [0, 0, 1],
        Facing::Up => [0, 1, 0],
        Facing::Down => [0, -1, 0],
    }
}

impl Play {
    pub(super) fn mount_on(&self, hit: Hit, face: Facing, base: Voxel) -> Option<Voxel> {
        let id = &self.materials.entries[base.id.index() as usize].state.id;
        let Some(wall) = self.materials.mounts.walls.get(id) else {
            return Some(base);
        };
        if face == Facing::Down || hit.normal != outward(face) {
            return None;
        }
        let at = hit.block;
        let v = self.world.get(at).ok()??;
        let shape = self.shapes.shape(v);
        // A swinging leaf cannot provide a stable attachment face.
        let support = &self.materials.entries[v.id.index() as usize].state.id;
        if shape == Shape::Empty || self.materials.doors.contains_key(support) {
            return None;
        }
        let parts = self
            .shapes
            .resolve(at, v, false, |n| self.world.get(n).ok().flatten());
        if face == Facing::Up {
            // A narrow post is enough if its center reaches the cell ceiling.
            return parts
                .boxes()
                .iter()
                .any(|&[x, _, z, r, t, s]| x < 8 && z < 8 && r > 8 && s > 8 && t == 16)
                .then_some(base);
        }
        // All sixteenths of the vertical face must be backed. Multiple parts
        // may form the face, e.g. the high side of a stair.
        let x_face = hit.normal[0] != 0;
        let edge = if hit.normal[0] + hit.normal[2] > 0 {
            16
        } else {
            0
        };
        let mut covered = [0u16; 16];
        for &[x, y, z, r, t, s] in parts.boxes() {
            let (a, b, lo, hi) = if x_face { (x, r, z, s) } else { (z, s, x, r) };
            if a != edge && b != edge {
                continue;
            }
            let mask = (((1u32 << hi) - 1) ^ ((1u32 << lo) - 1)) as u16;
            for row in &mut covered[y as usize..t as usize] {
                *row |= mask;
            }
        }
        if covered != [u16::MAX; 16] {
            return None;
        }
        self.materials.resolve(&StateRef {
            id: wall.clone(),
            properties: BTreeMap::from([(
                "facing".into(),
                serde_json::to_value(face).ok()?.as_str()?.into(),
            )]),
        })
    }

    pub(super) fn attached_to(&self, support: Block) -> Option<Vec<(Block, Stack)>> {
        let mut result = Vec::new();
        if self.materials.mounts.walls.is_empty()
            || self
                .world
                .get(support)
                .ok()?
                .is_none_or(|v| self.shapes.shape(v) == Shape::Empty)
        {
            return Some(result);
        }
        for pos in flow::around(support.0).into_iter().skip(1) {
            let at = Block(pos);
            if !self.bounds.contains(at) {
                continue;
            }
            // Never remove the support if a neighbouring chunk cannot be queried.
            let Some(v) = self.world.get(at).ok()? else {
                continue;
            };
            let id = &self.materials.entries[v.id.index() as usize].state.id;
            if !self.materials.mounts.contains(id) {
                continue;
            }
            let normal = outward(v.state?.facing);
            if (0..3).all(|axis| pos[axis] - normal[axis] == support.0[axis]) {
                result.push((at, self.materials.mounts.recovery(id)?));
            }
        }
        Some(result)
    }
}
