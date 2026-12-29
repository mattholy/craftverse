//! Incremental section meshes with neighbour-presence fingerprints.

use super::{Quad, section_mesh};
use crate::{
    coords::{Block, Section},
    world::{Cell, SectionData},
};
use std::collections::BTreeMap;

/// Cached mesh plus the build inputs that produced it.
#[derive(Debug)]
pub struct SectionMesh {
    pub quads: Vec<Quad>,
    pub revision: u64,
    /// Face-neighbour availability in `Face::ALL` order.
    pub neighbors: [bool; 6],
}

/// Rebuilds a section only when its revision or neighbour presence changes.
#[derive(Default)]
pub struct MeshCache {
    entries: BTreeMap<Section, SectionMesh>,
}

impl MeshCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, section: Section) -> Option<&SectionMesh> {
        self.entries.get(&section)
    }

    pub fn quads(&self, section: Section) -> Option<&[Quad]> {
        self.entries.get(&section).map(|m| m.quads.as_slice())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns true when this call rebuilt `origin`. Unchanged fingerprints
    /// keep the previous mesh. `cell` must match `neighbors` for border blocks.
    pub fn ensure(
        &mut self,
        origin: Section,
        revision: u64,
        data: &SectionData,
        neighbors: [bool; 6],
        cell: impl Fn(Block) -> Cell,
    ) -> bool {
        if let Some(cached) = self.entries.get(&origin)
            && cached.revision == revision
            && cached.neighbors == neighbors
        {
            return false;
        }
        let quads = section_mesh(origin, data, cell);
        self.entries.insert(
            origin,
            SectionMesh {
                quads,
                revision,
                neighbors,
            },
        );
        true
    }

    pub fn retain(&mut self, keep: impl Fn(Section) -> bool) {
        self.entries.retain(|&section, _| keep(section));
    }
}
