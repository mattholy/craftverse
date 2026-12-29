use super::{Cell, ChunkPos};
use crate::{
    WorldBounds,
    coords::{Block, SIDE, Section},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revision {
    pub base: u64,
    pub current: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub before: Cell,
    pub after: Cell,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Commit {
    pub changes: BTreeMap<Block, Change>,
    pub revisions: BTreeMap<ChunkPos, Revision>,
    /// Mesh invalidations include adjoining faces, even in nonresident chunks.
    pub affected: BTreeSet<Section>,
}

pub(super) fn invalidate(affected: &mut BTreeSet<Section>, bounds: WorldBounds, block: Block) {
    let (section, local) = block.split();
    affected.insert(section);
    for (axis, coordinate) in local.xyz().into_iter().enumerate() {
        let step = match i64::from(coordinate) {
            0 => -1,
            n if n == SIDE - 1 => 1,
            _ => continue,
        };
        let mut neighbor = block;
        if let Some(v) = block.0[axis].checked_add(step) {
            neighbor.0[axis] = v;
            if bounds.contains(neighbor) {
                affected.insert(neighbor.split().0);
            }
        }
    }
}
