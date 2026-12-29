//! Deterministic admission and delivery, independent of host threading.
mod queue;
pub use queue::{LoadQueue, Priority, View};

use crate::{
    terrain::dimensions::Scope,
    world::{ChunkPos, Commit},
};
use std::{collections::BTreeMap, sync::Arc};

/// Horizontal keys are chunk coordinates, or tile indices for Horizon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Section(i64),
    Mesh(i64),
    Horizon,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub scope: Scope,
    pub pos: ChunkPos,
    pub layer: Layer,
}

#[derive(Debug)]
pub struct Ticket {
    owner: Arc<()>,
    id: u64,
    key: Key,
    revision: u64,
}

impl Ticket {
    pub fn key(&self) -> &Key {
        &self.key
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn id(&self) -> u64 {
        self.id
    }
}

enum State {
    Waiting,
    Running(u64),
    Ready(Box<[i32]>),
}
struct Entry {
    revision: u64,
    state: State,
}

/// Only the owning scheduler can publish a result. Dispatch IDs are unique
/// across edits, cancellation and re-entry, including at the same revision.
#[derive(Default)]
pub struct Stream {
    owner: Arc<()>,
    sequence: u64,
    queue: LoadQueue<Key>,
    entries: BTreeMap<Key, Entry>,
}

impl Stream {
    pub fn request(&mut self, key: Key, revision: u64, priority: Priority) {
        if let Some(old) = self.entries.get(&key) {
            if old.revision > revision {
                return;
            }
            if old.revision == revision {
                if matches!(old.state, State::Waiting) {
                    self.queue.offer(key, priority);
                }
                return;
            }
            self.cancel(&key);
        }
        self.queue.offer(key.clone(), priority);
        self.entries.insert(
            key,
            Entry {
                revision,
                state: State::Waiting,
            },
        );
    }

    pub fn dispatch(&mut self) -> Option<Ticket> {
        let id = self.sequence.checked_add(1)?;
        let key = self.queue.pop()?;
        self.sequence = id;
        let entry = self.entries.get_mut(&key).unwrap();
        entry.state = State::Running(id);
        Some(Ticket {
            owner: self.owner.clone(),
            id,
            key,
            revision: entry.revision,
        })
    }

    pub fn current(&self, t: &Ticket) -> bool {
        Arc::ptr_eq(&self.owner, &t.owner)
            && self.entries.get(&t.key).is_some_and(|e| {
                matches!(e.state,State::Running(id) if id==t.id) && e.revision == t.revision
            })
    }

    pub fn finish(&mut self, t: Ticket, data: Box<[i32]>) -> bool {
        if !self.current(&t) {
            return false;
        }
        self.entries.get_mut(&t.key).unwrap().state = State::Ready(data);
        true
    }

    pub fn get(&self, key: &Key) -> Option<&[i32]> {
        match &self.entries.get(key)?.state {
            State::Ready(data) => Some(data),
            _ => None,
        }
    }

    pub fn cancel(&mut self, key: &Key) {
        self.queue.cancel(key);
        self.entries.remove(key);
    }

    /// Invalidate edited data and all meshes sharing an edited face,
    /// including a neighbour whose own revision has not changed.
    pub fn edited(&mut self, scope: &Scope, commit: &Commit) {
        for section in &commit.affected {
            let [x, y, z] = section.0;
            let pos = ChunkPos(x, z);
            self.cancel(&Key {
                scope: scope.clone(),
                pos,
                layer: Layer::Mesh(y),
            });
            if commit.revisions.contains_key(&pos) {
                self.cancel(&Key {
                    scope: scope.clone(),
                    pos,
                    layer: Layer::Section(y),
                });
            }
        }
    }
}
