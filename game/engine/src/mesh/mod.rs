//! Face-culled meshes over world sections. Pure geometry; no GPU types.

use crate::{
    coords::{Block, Section},
    world::{Cell, SectionData},
};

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

/// One visible quad of a present voxel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Quad {
    pub block: Block,
    pub face: Face,
}

fn occludes(cell: Cell) -> bool {
    matches!(cell, Some(voxel) if voxel.opaque)
}

/// Emit every face of a present voxel in `section` that `cell` does not occlude.
/// `cell` must resolve blocks in neighbouring sections so shared faces cull
/// consistently; treating a missing neighbour as air emits a temporary border face.
/// Output order follows section cell order, then `Face::ALL`.
pub fn section_quads(
    origin: Section,
    section: &SectionData,
    cell: impl Fn(Block) -> Cell,
) -> Vec<Quad> {
    let mut quads = Vec::new();
    for (local, _) in section.cells() {
        let Some(block) = origin.block(local) else {
            continue;
        };
        for face in Face::ALL {
            let occluded = face
                .neighbor(block)
                .is_some_and(|neighbor| occludes(cell(neighbor)));
            if !occluded {
                quads.push(Quad { block, face });
            }
        }
    }
    quads
}
