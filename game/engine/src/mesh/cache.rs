//! Incremental section meshes with exact border occlusion checks.

use super::{Face, Quad, Surface, filtered_quads, merge_quads, occludes};
use crate::{
    coords::{Block, Local, SIDE, Section},
    world::{Cell, ChunkPos, Commit, SectionData, Voxel, World},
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
    border: Vec<([i8; 3], Cell)>,
    uniform: Option<(Voxel, [bool; 6])>,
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

    /// Whole homogeneous sections only need one comparison per border.
    /// Fall back to exact cell tests on any mixed neighbour.
    pub fn ensure_world(
        &mut self,
        origin: Section,
        revision: u64,
        data: &SectionData,
        neighbors: [bool; 6],
        world: &World,
    ) -> bool {
        self.ensure_world_filtered(origin, revision, data, neighbors, world, |_, _, _| false)
    }

    /// Suppress additional interfaces before greedy merging, e.g. water against
    /// a waterlogged plant. The predicate receives (source, adjacent position,
    /// adjacent voxel) and must be fixed for the lifetime of this cache.
    pub fn ensure_world_filtered(
        &mut self,
        origin: Section,
        revision: u64,
        data: &SectionData,
        neighbors: [bool; 6],
        world: &World,
        filter: impl Fn(Voxel, Block, Voxel) -> bool,
    ) -> bool {
        let ordinary = |cache: &mut Self| {
            cache.ensure_filtered(
                origin,
                revision,
                data,
                neighbors,
                |b| world.get(b).ok().flatten(),
                &filter,
            )
        };
        let Some(voxel) = data.uniform() else {
            return ordinary(self);
        };
        let mut hidden = [false; 6];
        for (i, face) in Face::ALL.into_iter().enumerate() {
            let n = face.normal();
            let [x, y, z] = std::array::from_fn(|j| origin.0[j] + n[j]);
            if let Some(adjacent) = world
                .chunk(ChunkPos(x, z))
                .ok()
                .and_then(|chunk| chunk.section(y))
            {
                let Some(other) = adjacent.uniform() else {
                    return ordinary(self);
                };
                hidden[i] = occludes(Some(other), voxel);
                // A heterogeneous transparent interface may vary across the plane.
                if !hidden[i] {
                    return ordinary(self);
                }
            }
        }
        let uniform = Some((voxel, hidden));
        if self.entries.get(&origin).is_some_and(|m| {
            m.revision == revision && m.neighbors == neighbors && m.uniform == uniform
        }) {
            return false;
        }
        let mut quads: Vec<_> = Face::ALL
            .into_iter()
            .zip(hidden)
            .filter(|&(_, h)| !h)
            .map(|(face, _)| {
                let corner = face
                    .normal()
                    .map(|n| if n > 0 { SIDE as u8 - 1 } else { 0 });
                Quad {
                    block: origin.block(Local::new(corner).unwrap()).unwrap(),
                    face,
                    span: [SIDE as u32; 2],
                    surface: Surface::of(voxel),
                }
            })
            .collect();
        // Preserve the same draw order as merge_quads, including transparent faces.
        quads.sort_unstable();
        self.entries.insert(
            origin,
            SectionMesh {
                quads,
                revision,
                neighbors,
                border: Vec::new(),
                uniform,
                identity: Arc::new(()),
            },
        );
        true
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
        self.ensure_filtered(origin, revision, data, neighbors, cell, |_, _, _| false)
    }

    fn ensure_filtered(
        &mut self,
        origin: Section,
        revision: u64,
        data: &SectionData,
        neighbors: [bool; 6],
        cell: impl Fn(Block) -> Cell,
        filter: impl Fn(Voxel, Block, Voxel) -> bool,
    ) -> bool {
        if let Some(cached) = self.entries.get(&origin)
            && cached.revision == revision
            && cached.neighbors == neighbors
            && cached.uniform.is_none()
            && cached.border.iter().all(|&(offset, expected)| {
                let block = Block(std::array::from_fn(|i| {
                    origin.0[i] * SIDE + i64::from(offset[i])
                }));
                cell(block) == expected
            })
        {
            return false;
        }
        let mut border = Vec::new();
        let quads = merge_quads(filtered_quads(
            origin,
            data,
            |block| {
                let value = cell(block);
                let offset = std::array::from_fn(|i| (block.0[i] - origin.0[i] * SIDE) as i8);
                border.push((offset, value));
                value
            },
            filter,
        ));
        self.entries.insert(
            origin,
            SectionMesh {
                quads,
                revision,
                neighbors,
                border,
                uniform: None,
                identity: Arc::new(()),
            },
        );
        true
    }

    pub fn retain(&mut self, keep: impl Fn(Section) -> bool) {
        self.entries.retain(|&section, _| keep(section));
    }
}
