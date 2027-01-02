//! Shared world storage. Runtime IDs belong to one registry palette.
use crate::{
    coords::SIDE,
    registry::{BlockState, RuntimeId},
};

pub const VOLUME: usize = (SIDE * SIDE * SIDE) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voxel {
    pub id: RuntimeId,
    pub state: Option<BlockState>,
    pub opaque: bool,
}

/// Air is distinct from every registry ID, including zero and missing slots.
pub type Cell = Option<Voxel>;

mod section;
pub use section::SectionData;

mod cover;
pub use cover::CoverStates;

mod chunk;
pub use chunk::{Chunk, ChunkPos, Generation, PendingSave, Phase, World, WorldError};

mod edit;
pub use edit::{Change, Commit, Revision};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Residency {
    pub sections: usize,
    pub occupied: usize,
    pub payload_bytes: usize,
}

mod height;
pub use height::Heights;
