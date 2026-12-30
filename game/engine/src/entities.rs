//! World-local stable identifiers and components. Never recycle a retired ID.
use crate::{coords::Block, physics::Aabb};
use crate::{
    physics::{Error, Space},
    world::ChunkPos,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EntityId(u64);

impl EntityId {
    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Components {
    pub body: Aabb,
    pub velocity: [i32; 3],
    pub target: Option<EntityId>,
}

#[derive(Default)]
pub struct Entities {
    index: BTreeMap<ChunkPos, BTreeSet<EntityId>>,
    last: u64,
    rows: BTreeMap<EntityId, Components>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityError {
    Exhausted,
    Missing(EntityId),
    InvalidSnapshot,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedEntity {
    id: EntityId,
    block: [i64; 3],
    offset: [i32; 3],
    size: [i32; 3],
    velocity: [i32; 3],
    target: Option<EntityId>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    last: u64,
    entities: Vec<SavedEntity>,
}

impl Entities {
    pub fn spawn(&mut self, body: Aabb) -> Result<EntityId, EntityError> {
        self.last = self.last.checked_add(1).ok_or(EntityError::Exhausted)?;
        let id = EntityId(self.last);
        self.rows.insert(
            id,
            Components {
                body,
                velocity: [0; 3],
                target: None,
            },
        );
        self.index_body(id, body);
        Ok(id)
    }

    pub fn get(&self, id: EntityId) -> Option<&Components> {
        self.rows.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (EntityId, &Components)> {
        self.rows.iter().map(|(&id, c)| (id, c))
    }

    pub fn set_motion(
        &mut self,
        id: EntityId,
        body: Aabb,
        velocity: [i32; 3],
    ) -> Result<(), EntityError> {
        let c = self.rows.get_mut(&id).ok_or(EntityError::Missing(id))?;
        let old = c.body;
        c.body = body;
        c.velocity = velocity;
        if !old.chunks().eq(body.chunks()) {
            self.unindex_body(id, old);
            self.index_body(id, body);
        }
        Ok(())
    }

    pub fn set_target(
        &mut self,
        id: EntityId,
        target: Option<EntityId>,
    ) -> Result<(), EntityError> {
        if let Some(other) = target
            && !self.rows.contains_key(&other)
        {
            return Err(EntityError::Missing(other));
        }
        self.rows
            .get_mut(&id)
            .ok_or(EntityError::Missing(id))?
            .target = target;
        Ok(())
    }

    pub fn despawn(&mut self, id: EntityId) -> Result<Components, EntityError> {
        let removed = self.rows.remove(&id).ok_or(EntityError::Missing(id))?;
        self.unindex_body(id, removed.body);
        for row in self.rows.values_mut() {
            if row.target == Some(id) {
                row.target = None;
            }
        }
        Ok(removed)
    }

    /// Include the high-water mark even when all entities have been removed.
    pub fn save(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&self.snapshot())
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        let entities = self
            .iter()
            .map(|(id, c)| {
                let (block, offset) = c.body.origin();
                SavedEntity {
                    id,
                    block: block.0,
                    offset,
                    size: c.body.size(),
                    velocity: c.velocity,
                    target: c.target,
                }
            })
            .collect();
        Snapshot {
            last: self.last,
            entities,
        }
    }

    pub fn restore(bytes: &[u8]) -> Result<Self, EntityError> {
        Self::from_snapshot(
            serde_json::from_slice(bytes).map_err(|_| EntityError::InvalidSnapshot)?,
        )
    }

    pub(crate) fn from_snapshot(snapshot: Snapshot) -> Result<Self, EntityError> {
        let invalid = EntityError::InvalidSnapshot;
        let Snapshot { last, entities } = snapshot;
        let mut result = Self {
            last,
            ..Self::default()
        };
        for e in entities {
            if e.id.0 == 0 || e.id.0 > last || result.rows.contains_key(&e.id) {
                return Err(invalid);
            }
            let body = Aabb::new(Block(e.block), e.offset, e.size).map_err(|_| invalid)?;
            if body.origin() != (Block(e.block), e.offset) {
                return Err(invalid);
            }
            result.index_body(e.id, body);
            result.rows.insert(
                e.id,
                Components {
                    body,
                    velocity: e.velocity,
                    target: e.target,
                },
            );
        }
        for c in result.rows.values() {
            if let Some(other) = c.target
                && !result.rows.contains_key(&other)
            {
                return Err(invalid);
            }
        }
        Ok(result)
    }
}

impl Entities {
    fn index_body(&mut self, id: EntityId, body: Aabb) {
        for pos in body.chunks() {
            self.index.entry(pos).or_default().insert(id);
        }
    }

    fn unindex_body(&mut self, id: EntityId, body: Aabb) {
        for pos in body.chunks() {
            let bucket = self.index.get_mut(&pos).expect("indexed body");
            bucket.remove(&id);
            if bucket.is_empty() {
                self.index.remove(&pos);
            }
        }
    }

    /// Snapshot tick membership before moving anything. An entity spanning
    /// several active chunks still runs exactly once, in stable ID order.
    pub fn active(&self, chunks: impl IntoIterator<Item = ChunkPos>) -> BTreeSet<EntityId> {
        chunks
            .into_iter()
            .filter_map(|p| self.index.get(&p))
            .flatten()
            .copied()
            .collect()
    }

    pub fn nearby(&self, area: Aabb) -> Vec<EntityId> {
        self.active(area.chunks())
            .into_iter()
            .filter(|id| self.rows[id].body.intersects(area))
            .collect()
    }

    /// One motion tick at the requested velocities. Sleep freezes all components.
    /// Failed sweeps leave the whole batch unchanged.
    pub fn step_active(
        &mut self,
        space: &Space<'_>,
        chunks: impl IntoIterator<Item = ChunkPos>,
        step_height: i32,
    ) -> Result<usize, (EntityId, Error)> {
        let mut updates = Vec::new();
        for id in self.active(chunks) {
            let c = self.rows[&id];
            let motion = space
                .move_body(c.body, c.velocity, step_height)
                .map_err(|e| (id, e))?;
            updates.push((id, motion.body, c.velocity));
        }
        let count = updates.len();
        for (id, body, velocity) in updates {
            self.set_motion(id, body, velocity)
                .expect("stable tick membership");
        }
        Ok(count)
    }
}
