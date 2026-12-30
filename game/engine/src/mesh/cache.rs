//! Incremental section meshes with exact border occlusion checks.

use super::{Quad, occludes, section_mesh};
use crate::{
    coords::{Block, SIDE, Section},
    world::{Cell, Commit, SectionData},
};
use std::{collections::BTreeMap, sync::Arc};

/// Cached mesh plus the build inputs that produced it.
#[derive(Debug)]
pub struct SectionMesh {
    pub quads: Vec<Quad>,
    pub revision: u64,
    /// Face-neighbour availability in `Face::ALL` order.
    pub neighbors: [bool; 6],
    // Only the external cells actually consulted by face culling, with
    // offsets in -1..=16. Interior cells never need re-sampling on a hit.
    border: Vec<([i8; 3], bool)>,
    pub(super) identity: Arc<()>,
}

/// One cache per dimension. Each rebuild retires its old upload identity.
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

    /// Propagate the world's invalidations, including unchanged neighbours.
    pub fn edited(&mut self, commit: &Commit) {
        for section in &commit.affected {
            self.entries.remove(section);
        }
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
            && cached.border.iter().all(|&(offset, expected)| {
                let block = Block(std::array::from_fn(|i| {
                    origin.0[i] * SIDE + i64::from(offset[i])
                }));
                occludes(cell(block)) == expected
            })
        {
            return false;
        }
        let mut border = Vec::new();
        let quads = section_mesh(origin, data, |block| {
            let value = cell(block);
            let offset = std::array::from_fn(|i| (block.0[i] - origin.0[i] * SIDE) as i8);
            border.push((offset, occludes(value)));
            value
        });
        self.entries.insert(
            origin,
            SectionMesh {
                quads,
                revision,
                neighbors,
                border,
                identity: Arc::new(()),
            },
        );
        true
    }

    pub fn retain(&mut self, keep: impl Fn(Section) -> bool) {
        self.entries.retain(|&section, _| keep(section));
    }
}
