use super::{
    Budget, Commit, Key, Layer, LoadQueue, Priority, Scope, Stats, Stream, Ticket, Window,
};
use crate::world::ChunkPos;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capacity {
    Simulation,
    Entries,
    Bytes,
    Disabled,
}

/// A stopped job stays visible until the host retries or the input changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadFailure {
    Oversized,
    AttemptsExhausted,
}

const MAX_ATTEMPTS: u8 = 3;

/// One shared admission budget. The active set and the work set are unions:
/// leaving a view only releases keys with no remaining subscriber.
pub struct Subscriptions {
    stream: Stream,
    simulation_limit: usize,
    views: BTreeMap<u64, Window>,
    active: BTreeSet<(Scope, ChunkPos)>,
    wanted: BTreeMap<Key, (Priority, u64)>,
    deferred: LoadQueue<Key>,
    attempts: BTreeMap<Key, u8>,
    stopped: BTreeMap<Key, LoadFailure>,
}

impl Subscriptions {
    pub fn new(budget: Budget, simulation_limit: usize) -> Self {
        Self {
            stream: Stream::new(budget),
            simulation_limit,
            views: BTreeMap::new(),
            active: BTreeSet::new(),
            wanted: BTreeMap::new(),
            deferred: LoadQueue::default(),
            attempts: BTreeMap::new(),
            stopped: BTreeMap::new(),
        }
    }

    /// Preflight the union before replacing a player's previous subscription.
    pub fn update(&mut self, player: u64, next: Option<Window>) -> Result<(), Capacity> {
        let mut work = BTreeMap::<Key, Priority>::new();
        let mut active = BTreeSet::new();
        let mut bytes = 0usize;
        let budget = self.stream.budget;
        for w in self
            .views
            .iter()
            .filter(|(id, _)| **id != player)
            .map(|(_, w)| w)
            .chain(next.iter())
        {
            for &pos in w.active() {
                active.insert((w.scope().clone(), pos));
                if active.len() > self.simulation_limit {
                    return Err(Capacity::Simulation);
                }
            }
            for (key, &priority) in w.work() {
                if let Some(old) = work.get_mut(key) {
                    *old = priority.min(*old);
                    continue;
                }
                if budget.queued == 0 || budget.workers == 0 {
                    return Err(Capacity::Disabled);
                }
                if work.len() >= budget.entries {
                    return Err(Capacity::Entries);
                }
                bytes = bytes
                    .checked_add(key.layer.bytes())
                    .filter(|&v| v <= budget.bytes)
                    .ok_or(Capacity::Bytes)?;
                work.insert(key.clone(), priority);
            }
        }
        if let Some(w) = next {
            self.views.insert(player, w);
        } else {
            self.views.remove(&player);
        }
        self.active = active;
        self.stream.retain(|k| work.contains_key(k));
        for key in self.wanted.keys() {
            if !work.contains_key(key) {
                self.deferred.cancel(key);
                self.attempts.remove(key);
                self.stopped.remove(key);
            }
        }
        self.wanted = work
            .into_iter()
            .map(|(key, p)| {
                let revision = self.wanted.get(&key).map_or(0, |&(_, r)| r);
                (key, (p, revision))
            })
            .collect();
        self.reconcile();
        Ok(())
    }

    fn reconcile(&mut self) {
        self.reap();
        for (key, &(p, r)) in &self.wanted {
            if self.stopped.contains_key(key) {
                continue;
            }
            if self.stream.entries.contains_key(key) {
                if self.stream.admit(key.clone(), r, p) {
                    continue;
                }
                // Never expose an obsolete snapshot while waiting for capacity.
                self.stream.cancel(key);
            }
            self.deferred.offer(key.clone(), p);
        }

        self.fill();
    }

    pub fn active(&self) -> &BTreeSet<(Scope, ChunkPos)> {
        &self.active
    }
    pub fn stats(&self) -> Stats {
        self.stream.stats()
    }
    pub fn deferred(&self) -> usize {
        self.deferred.len()
    }

    fn fill(&mut self) {
        while let Some(key) = self.deferred.peek() {
            let (p, r) = self.wanted[key];
            if !self.stream.admit(key.clone(), r, p) {
                break;
            }
            self.deferred.pop();
        }
    }

    pub fn dispatch(&mut self) -> Option<Ticket> {
        self.reap();
        self.fill();
        self.stream.dispatch()
    }

    pub fn current(&self, t: &Ticket) -> bool {
        self.stream.current(t)
    }
    pub fn finish(&mut self, t: Ticket, data: Box<[i32]>) -> bool {
        if !self.stream.current(&t) {
            return false;
        }
        let key = t.key.clone();
        self.attempts.remove(&key);
        if !self.stream.finish(t, data) {
            self.stopped.insert(key, LoadFailure::Oversized);
            return false;
        }
        true
    }

    fn reap(&mut self) {
        for key in self.stream.reap() {
            self.failed_attempt(key);
        }
    }

    fn failed_attempt(&mut self, key: Key) {
        let attempts = self.attempts.entry(key.clone()).or_default();
        *attempts += 1;
        if *attempts >= MAX_ATTEMPTS {
            self.stopped.insert(key, LoadFailure::AttemptsExhausted);
        } else {
            self.deferred.offer(key.clone(), self.wanted[&key].0);
        }
    }

    pub fn fail(&mut self, t: Ticket) {
        if self.stream.current(&t) {
            let key = t.key.clone();
            self.stream.fail(t);
            self.failed_attempt(key);
        }
    }

    pub fn failures(&self) -> &BTreeMap<Key, LoadFailure> {
        &self.stopped
    }

    pub fn retry(&mut self, key: &Key) -> bool {
        if self.stopped.remove(key).is_none() {
            return false;
        }
        self.attempts.remove(key);
        self.deferred.offer(key.clone(), self.wanted[key].0);
        true
    }

    pub fn get(&self, player: u64, key: &Key) -> Option<&[i32]> {
        self.views.get(&player)?.work().get(key)?;
        self.stream.get(key)
    }

    /// The host supplies the latest source snapshot to the next dispatched job.
    pub fn edited(&mut self, scope: &Scope, edit: &Commit) {
        Stream::invalidated(scope, edit, |key| {
            self.stream.cancel(&key);
            self.stopped.remove(&key);
            self.attempts.remove(&key);
        });
        for (key, (_, r)) in &mut self.wanted {
            if &key.scope != scope || key.layer == Layer::Horizon {
                continue;
            }
            if let Some(rev) = edit.revisions.get(&key.pos)
                && rev.current > *r
            {
                self.stopped.remove(key);
                self.attempts.remove(key);
                *r = rev.current;
            }
        }
        self.reconcile();
    }
}

impl Window {
    /// Opt in when the host has section snapshots for mesh building.
    pub fn with_meshes(mut self) -> Self {
        let meshes: Vec<_> = self
            .work
            .iter()
            .filter_map(|(k, p)| {
                let Layer::Section(y) = k.layer else {
                    return None;
                };
                Some((
                    Key {
                        layer: Layer::Mesh(y),
                        ..k.clone()
                    },
                    *p,
                ))
            })
            .collect();
        self.work.extend(meshes);
        self
    }
}
