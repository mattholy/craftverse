//! Face-culled meshes over world sections. Pure geometry; no GPU types.

use crate::{
    coords::{Block, Section},
    registry::{BlockState, RuntimeId},
    world::{Cell, SectionData, Voxel},
};
use std::collections::{BTreeMap, BTreeSet};

mod cache;
pub use cache::{MeshCache, SectionMesh};

mod view;
pub use view::{FramePlan, Frustum, Pose, ViewPlanner, cull, section_aabb, visible_set};

mod lod;
pub use lod::{FarCache, FarJob, Level, Sample, TileKey, screen_px, select_level, select_stable};

/// Unit-cube face. +X east, +Y up, +Z south.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl Face {
    pub const ALL: [Self; 6] = [
        Self::PosX,
        Self::NegX,
        Self::PosY,
        Self::NegY,
        Self::PosZ,
        Self::NegZ,
    ];

    /// Outward normal in whole blocks.
    pub fn normal(self) -> [i64; 3] {
        match self {
            Self::PosX => [1, 0, 0],
            Self::NegX => [-1, 0, 0],
            Self::PosY => [0, 1, 0],
            Self::NegY => [0, -1, 0],
            Self::PosZ => [0, 0, 1],
            Self::NegZ => [0, 0, -1],
        }
    }

    /// In-plane axes used as the greedy merge grid, as block-coordinate indices.
    pub fn plane(self) -> [usize; 2] {
        match self {
            Self::PosX | Self::NegX => [1, 2],
            Self::PosY | Self::NegY => [0, 2],
            Self::PosZ | Self::NegZ => [0, 1],
        }
    }

    /// Coordinate of the outward face plane along the normal axis.
    /// The block occupies `[x, x+1)`, so negative faces sit at `x` and
    /// positive faces at `x+1`.
    pub fn plane_at(self, block: Block) -> i64 {
        let n = self.normal();
        for (i, d) in n.into_iter().enumerate() {
            if d != 0 {
                return if d > 0 { block.0[i] + 1 } else { block.0[i] };
            }
        }
        0
    }

    /// Adjacent block that occludes this face when opaque. None on overflow.
    pub fn neighbor(self, block: Block) -> Option<Block> {
        let [dx, dy, dz] = self.normal();
        Some(Block([
            block.0[0].checked_add(dx)?,
            block.0[1].checked_add(dy)?,
            block.0[2].checked_add(dz)?,
        ]))
    }
}

/// Texture and light identity. Merge never crosses a surface break.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Surface {
    pub material: RuntimeId,
    pub state: Option<BlockState>,
}

impl Surface {
    pub fn of(voxel: crate::world::Voxel) -> Self {
        Self {
            material: voxel.id,
            state: voxel.state,
        }
    }
}

/// One visible patch of a present voxel. Unit faces have `span == [1, 1]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Quad {
    pub block: Block,
    pub face: Face,
    /// Extents along `face.plane()`, in whole blocks. Both at least 1.
    pub span: [u32; 2],
    pub surface: Surface,
}

// Identical transparent materials have no internal interface.
fn occludes(cell: Cell, source: crate::world::Voxel) -> bool {
    cell.is_some_and(|v| v.opaque || v == source)
}

/// Emit every unit face of a present voxel in `section` that `cell` does not occlude.
/// `cell` must resolve blocks in neighbouring sections so shared faces cull
/// consistently; treating a missing neighbour as air emits a temporary border face.
/// Output order follows section cell order, then `Face::ALL`.
pub fn section_quads(
    origin: Section,
    section: &SectionData,
    cell: impl FnMut(Block) -> Cell,
) -> Vec<Quad> {
    filtered_quads(origin, section, cell, |_, _, _| false)
}

fn filtered_quads(
    origin: Section,
    section: &SectionData,
    mut cell: impl FnMut(Block) -> Cell,
    hidden: impl Fn(Voxel, Block, Voxel) -> bool,
) -> Vec<Quad> {
    let mut quads = Vec::new();
    for (local, voxel) in section.cells() {
        let Some(block) = origin.block(local) else {
            continue;
        };
        let surface = Surface::of(voxel);
        for face in Face::ALL {
            let occluded = match face.neighbor(block) {
                None => false,
                Some(neighbor) => {
                    let (n_section, n_local) = neighbor.split();
                    let n_cell = if n_section == origin {
                        section.get(n_local)
                    } else {
                        cell(neighbor)
                    };
                    occludes(n_cell, voxel) || n_cell.is_some_and(|v| hidden(voxel, neighbor, v))
                }
            };
            if !occluded {
                quads.push(Quad {
                    block,
                    face,
                    span: [1, 1],
                    surface,
                });
            }
        }
    }
    quads
}

/// Greedy-merge coplanar unit faces that share `face`, `surface` and the
/// normal-axis plane. Never merges across texture or brightness breaks.
/// Deterministic: lowest in-plane corner first, then wider, then taller.
pub fn merge_quads(unit: impl IntoIterator<Item = Quad>) -> Vec<Quad> {
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    struct Key {
        face: Face,
        surface: Surface,
        plane: i64,
    }

    let mut groups: BTreeMap<Key, BTreeSet<(i64, i64)>> = BTreeMap::new();
    let mut sample: BTreeMap<Key, Quad> = BTreeMap::new();
    for quad in unit {
        assert!(quad.span == [1, 1], "merge_quads consumes unit faces");
        let [a, b] = quad.face.plane();
        let key = Key {
            face: quad.face,
            surface: quad.surface,
            plane: quad.face.plane_at(quad.block),
        };
        groups
            .entry(key)
            .or_default()
            .insert((quad.block.0[a], quad.block.0[b]));
        sample.entry(key).or_insert(quad);
    }

    let mut out = Vec::new();
    for (key, mut free) in groups {
        let [ia, ib] = key.face.plane();
        let proto = sample[&key];
        while let Some((a, b)) = free.iter().next().copied() {
            free.remove(&(a, b));
            let mut width = 1u32;
            while free.remove(&(a + i64::from(width), b)) {
                width += 1;
            }
            let mut height = 1u32;
            loop {
                let next = b + i64::from(height);
                let mut complete = true;
                for da in 0..width {
                    if !free.contains(&(a + i64::from(da), next)) {
                        complete = false;
                        break;
                    }
                }
                if !complete {
                    break;
                }
                for da in 0..width {
                    free.remove(&(a + i64::from(da), next));
                }
                height += 1;
            }
            let mut block = proto.block;
            block.0[ia] = a;
            block.0[ib] = b;
            out.push(Quad {
                block,
                face: key.face,
                span: [width, height],
                surface: key.surface,
            });
        }
    }
    out.sort();
    out
}

/// Cull then greedy-merge. Homogeneous boxes collapse to 6 patches.
pub fn section_mesh(
    origin: Section,
    section: &SectionData,
    cell: impl FnMut(Block) -> Cell,
) -> Vec<Quad> {
    merge_quads(section_quads(origin, section, cell))
}
