//! Deterministic admission and delivery, independent of host threading.
mod budget;
use budget::Reservation;
pub use budget::{Budget, Stats};
use std::sync::atomic::{AtomicUsize, Ordering};
mod queue;
pub use queue::{LoadQueue, Priority, View};

use crate::{
    terrain::dimensions::Scope,
    world::{ChunkPos, Commit},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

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

// Only unacknowledged drops post a notice. A dispatch ID protects a later
// request for the same key from delayed cancellation.
type Abandoned = Mutex<Vec<(Key, u64)>>;

#[derive(Debug)]
#[must_use = "Return to finish or fail, even after cancellation"]
pub struct Ticket {
    reservation: Option<Reservation>,
    owner: Arc<Abandoned>,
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

impl Drop for Ticket {
    fn drop(&mut self) {
        if self.reservation.take().is_some() {
            self.owner.lock().unwrap().push((self.key.clone(), self.id));
        }
    }
}

enum State {
    Waiting,
    Running(u64),
    Ready(Box<[i32]>),
}
struct Entry {
    // While running, the ticket alone owns the buffer budget.
    reservation: Option<Reservation>,
    revision: u64,
    state: State,
}

/// Only the owning scheduler can publish a result. Dispatch IDs are unique
/// across edits, cancellation and re-entry, including at the same revision.
#[derive(Default)]
pub struct Stream {
    budget: Budget,
    total: Arc<AtomicUsize>,
    recycled: usize,
    owner: Arc<Abandoned>,
    sequence: u64,
    queue: LoadQueue<Key>,
    entries: BTreeMap<Key, Entry>,
}

impl Stream {
    pub fn new(budget: Budget) -> Self {
        Self {
            budget,
            ..Self::default()
        }
    }
    pub fn stats(&self) -> Stats {
        Stats {
            queued: self.queue.len(),
            running: Arc::strong_count(&self.owner) - 1,
            ready: self
                .entries
                .values()
                .filter(|e| matches!(e.state, State::Ready(_)))
                .count(),
            reserved_bytes: self.total.load(Ordering::Relaxed),
            recycled: self.recycled,
        }
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&Key) -> bool) {
        self.entries.retain(|k, e| {
            if keep(k) {
                return true;
            }
            self.queue.cancel(k);
            self.recycled += usize::from(matches!(e.state, State::Ready(_)));
            false
        })
    }

    /// Rejected replacements leave the previous admission intact. Call cancel
    /// when the old revision is no longer usable, even as a fallback.
    pub fn request(&mut self, key: Key, revision: u64, priority: Priority) -> bool {
        self.reap();
        self.admit(key, revision, priority)
    }

    fn reap(&mut self) -> Vec<Key> {
        let notices = std::mem::take(&mut *self.owner.lock().unwrap());
        let mut lost = Vec::new();
        for (key, id) in notices {
            if self
                .entries
                .get(&key)
                .is_some_and(|entry| matches!(entry.state, State::Running(n) if n == id))
            {
                self.entries.remove(&key);
                lost.push(key);
            }
        }
        lost
    }

    fn admit(&mut self, key: Key, revision: u64, priority: Priority) -> bool {
        if let Some(old) = self.entries.get_mut(&key) {
            if old.revision > revision {
                return true;
            }
            if old.revision == revision {
                if matches!(old.state, State::Waiting) {
                    self.queue.offer(key, priority);
                }
                return true;
            }
            if !matches!(old.state, State::Waiting) && self.queue.len() >= self.budget.queued {
                return false;
            }
            // A live worker keeps its own buffer. Otherwise reuse the same
            // layer's reservation and, for waiting work, its queue position.
            if !matches!(old.state, State::Running(_)) {
                self.recycled += usize::from(matches!(old.state, State::Ready(_)));
                old.revision = revision;
                old.state = State::Waiting;
                self.queue.offer(key, priority);
                return true;
            }
        } else if self.entries.len() >= self.budget.entries
            || self.queue.len() >= self.budget.queued
        {
            return false;
        }
        let Some(reservation) =
            Reservation::acquire(&self.total, key.layer.bytes(), self.budget.bytes)
        else {
            return false;
        };
        self.queue.offer(key.clone(), priority);
        self.entries.insert(
            key,
            Entry {
                reservation: Some(reservation),
                revision,
                state: State::Waiting,
            },
        );
        true
    }

    pub fn dispatch(&mut self) -> Option<Ticket> {
        if Arc::strong_count(&self.owner) > self.budget.workers {
            return None;
        }
        let id = self.sequence.checked_add(1)?;
        let key = self.queue.pop()?;
        self.sequence = id;
        let entry = self.entries.get_mut(&key).unwrap();
        entry.state = State::Running(id);
        Some(Ticket {
            reservation: entry.reservation.take(),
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

    pub fn fail(&mut self, mut t: Ticket) {
        if self.current(&t) {
            t.reservation.take();
            self.cancel(&t.key);
        }
    }

    pub fn finish(&mut self, mut t: Ticket, data: Box<[i32]>) -> bool {
        if !self.current(&t) {
            return false;
        }
        let reservation = t.reservation.take().unwrap();
        if size_of_val(data.as_ref()) > reservation.bytes {
            self.cancel(&t.key);
            return false;
        }
        let entry = self.entries.get_mut(&t.key).unwrap();
        entry.reservation = Some(reservation);
        entry.state = State::Ready(data);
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
        if self
            .entries
            .remove(key)
            .is_some_and(|e| matches!(e.state, State::Ready(_)))
        {
            self.recycled += 1;
        }
    }

    /// Invalidate edited data and all meshes sharing an edited face,
    /// including a neighbour whose own revision has not changed.
    pub fn edited(&mut self, scope: &Scope, commit: &Commit) {
        Self::invalidated(scope, commit, |key| self.cancel(&key));
    }

    fn invalidated(scope: &Scope, commit: &Commit, mut visit: impl FnMut(Key)) {
        for &ChunkPos(x, z) in commit.revisions.keys() {
            visit(Key {
                scope: scope.clone(),
                pos: ChunkPos(x.div_euclid(TILE_CHUNKS), z.div_euclid(TILE_CHUNKS)),
                layer: Layer::Horizon,
            });
        }
        for section in &commit.affected {
            let [x, y, z] = section.0;
            let pos = ChunkPos(x, z);
            visit(Key {
                scope: scope.clone(),
                pos,
                layer: Layer::Mesh(y),
            });
            if commit.revisions.contains_key(&pos) {
                visit(Key {
                    scope: scope.clone(),
                    pos,
                    layer: Layer::Section(y),
                });
            }
        }
    }
}

mod window;
pub use window::{Radii, SAMPLE_STEP, TILE_CHUNKS, TILE_SIDE, Window, WindowError, WindowLimits};

mod horizon;
pub use horizon::horizon_tile;

mod subscriptions;
pub use subscriptions::{Capacity, LoadFailure, Subscriptions};
