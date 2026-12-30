use super::Layer;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub queued: usize,
    pub workers: usize,
    /// Waiting + running + ready entries, across all scopes.
    pub entries: usize,
    /// Covers result buffers, including reservations for outstanding work.
    pub bytes: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            queued: 128,
            workers: 8,
            entries: 4096,
            bytes: 64 * 1024 * 1024,
        }
    }
}

impl Layer {
    pub fn bytes(self) -> usize {
        match self {
            Self::Section(_) => crate::world::VOLUME * size_of::<i32>(),
            // At most six unmerged faces per occupied cell, including
            // alternating transparent materials. Reserve a full quad per face.
            Self::Mesh(_) => {
                crate::world::VOLUME * crate::mesh::Face::ALL.len() * size_of::<crate::mesh::Quad>()
            }
            Self::Horizon => (super::TILE_SIDE * super::TILE_SIDE) as usize * size_of::<i32>(),
        }
    }
}

/// A cancelled worker still owns its reservation until it acknowledges or exits.
#[derive(Debug)]
pub(super) struct Reservation {
    total: Arc<AtomicUsize>,
    pub bytes: usize,
}
impl Reservation {
    pub fn acquire(total: &Arc<AtomicUsize>, bytes: usize, limit: usize) -> Option<Self> {
        total
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(bytes).filter(|&n| n <= limit)
            })
            .ok()?;
        Some(Self {
            total: total.clone(),
            bytes,
        })
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        self.total.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub queued: usize,
    pub running: usize,
    pub ready: usize,
    pub reserved_bytes: usize,
    pub recycled: usize,
}
