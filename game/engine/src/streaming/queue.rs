use crate::world::ChunkPos;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy)]
pub struct View {
    pub center: ChunkPos,
    /// Horizontal heading. A zero vector gives an omnidirectional view.
    pub heading: [i32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Priority {
    outside: bool,
    distance: u128,
}

impl View {
    /// A 90 degree cone, evaluated without converting absolute world coordinates to floats.
    pub fn priority(self, ChunkPos(x, z): ChunkPos) -> Priority {
        let dx = i128::from(x) - i128::from(self.center.0);
        let dz = i128::from(z) - i128::from(self.center.1);
        let [a, b] = self.heading.map(i128::from);
        Priority {
            outside: dx * a + dz * b < (dx * b - dz * a).abs(),
            distance: dx
                .unsigned_abs()
                .pow(2)
                .saturating_add(dz.unsigned_abs().pow(2)),
        }
    }
}

/// Index each request by priority and arrival. Reprioritization never resets age.
pub struct LoadQueue<K> {
    requests: BTreeMap<K, (Priority, u64)>,
    order: BTreeSet<(Priority, u64)>,
    arrivals: BTreeMap<u64, K>,
    sequence: u64,
    burst: u8,
}

impl<K> Default for LoadQueue<K> {
    fn default() -> Self {
        Self {
            requests: BTreeMap::new(),
            order: BTreeSet::new(),
            arrivals: BTreeMap::new(),
            sequence: 0,
            burst: 0,
        }
    }
}

impl<K: Ord + Clone> LoadQueue<K> {
    pub fn len(&self) -> usize {
        self.requests.len()
    }
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }
    pub fn offer(&mut self, key: K, priority: Priority) {
        if let Some(entry) = self.requests.get_mut(&key) {
            if entry.0 != priority {
                self.order.remove(entry);
                entry.0 = priority;
                self.order.insert(*entry);
            }
            return;
        }
        self.sequence = self
            .sequence
            .checked_add(1)
            .expect("arrival sequence exhausted");
        self.arrivals.insert(self.sequence, key.clone());
        self.requests.insert(key, (priority, self.sequence));
        self.order.insert((priority, self.sequence));
    }
    pub fn cancel(&mut self, key: &K) -> bool {
        let Some(entry) = self.requests.remove(key) else {
            return false;
        };
        self.order.remove(&entry);
        self.arrivals.remove(&entry.1);
        true
    }
    fn next(&self) -> Option<u64> {
        Some(if self.burst == 7 {
            *self.arrivals.first_key_value()?.0
        } else {
            self.order.first()?.1
        })
    }
    pub fn peek(&self) -> Option<&K> {
        self.arrivals.get(&self.next()?)
    }
    pub fn pop(&mut self) -> Option<K> {
        let id = self.next()?;
        self.burst = (self.burst + 1) % 8;
        let key = self.arrivals.remove(&id).unwrap();
        self.order.remove(&self.requests.remove(&key).unwrap());
        Some(key)
    }
}
