use super::{Cell, SectionData};
use crate::{WorldBounds, coords::Block};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChunkPos(pub i64, pub i64);

impl From<Block> for ChunkPos {
    fn from(block: Block) -> Self {
        let [x, _, z] = block.split().0.0;
        Self(x, z)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Requested,
    Generating,
    Ready,
    Dirty,
    Saving,
    Unloaded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldError {
    OutOfBounds(Block),
    WrongPhase(ChunkPos, Phase),
}

pub struct Chunk {
    phase: Phase,
    sections: BTreeMap<i64, SectionData>,
}

impl Chunk {
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn sections(&self) -> impl Iterator<Item = (i64, &SectionData)> {
        self.sections.iter().map(|(&y, data)| (y, data))
    }

    fn get(&self, block: Block) -> Cell {
        let (section, local) = block.split();
        self.sections.get(&section.0[1]).and_then(|s| s.get(local))
    }

    fn put(&mut self, block: Block, value: Cell) {
        let (section, local) = block.split();
        let y = section.0[1];
        let data = self.sections.entry(y).or_default();
        data.set(local, value);
        if data.occupied() == 0 {
            self.sections.remove(&y);
        }
        self.phase = Phase::Dirty;
    }
}

#[derive(Default)]
pub struct World {
    bounds: WorldBounds,
    chunks: BTreeMap<ChunkPos, Chunk>,
}

impl World {
    pub fn new(bounds: WorldBounds) -> Self {
        Self {
            bounds,
            chunks: BTreeMap::new(),
        }
    }

    pub fn phase(&self, pos: ChunkPos) -> Phase {
        self.chunks.get(&pos).map_or(Phase::Unloaded, Chunk::phase)
    }

    fn require(&self, pos: ChunkPos, expected: Phase) -> Result<(), WorldError> {
        let actual = self.phase(pos);
        if actual == expected {
            Ok(())
        } else {
            Err(WorldError::WrongPhase(pos, actual))
        }
    }

    pub fn request(&mut self, pos: ChunkPos) -> Result<(), WorldError> {
        self.require(pos, Phase::Unloaded)?;
        self.chunks.insert(
            pos,
            Chunk {
                phase: Phase::Requested,
                sections: BTreeMap::new(),
            },
        );
        Ok(())
    }

    pub fn begin_generation(&mut self, pos: ChunkPos) -> Result<(), WorldError> {
        self.require(pos, Phase::Requested)?;
        self.chunks.get_mut(&pos).unwrap().phase = Phase::Generating;
        Ok(())
    }

    pub fn finish_generation(&mut self, pos: ChunkPos) -> Result<(), WorldError> {
        self.require(pos, Phase::Generating)?;
        self.chunks.get_mut(&pos).unwrap().phase = Phase::Ready;
        Ok(())
    }

    pub fn unload(&mut self, pos: ChunkPos) -> Result<(), WorldError> {
        self.require(pos, Phase::Ready)?;
        self.chunks.remove(&pos);
        Ok(())
    }

    pub fn get(&self, block: Block) -> Result<Cell, WorldError> {
        if !self.bounds.contains(block) {
            return Err(WorldError::OutOfBounds(block));
        }
        let pos = ChunkPos::from(block);
        match self.phase(pos) {
            Phase::Ready | Phase::Dirty => Ok(self.chunks[&pos].get(block)),
            phase => Err(WorldError::WrongPhase(pos, phase)),
        }
    }

    pub fn set(&mut self, block: Block, value: Cell) -> Result<Cell, WorldError> {
        let old = self.get(block)?;
        if old != value {
            self.chunks
                .get_mut(&block.into())
                .unwrap()
                .put(block, value);
        }
        Ok(old)
    }

    pub fn begin_save(&mut self, pos: ChunkPos) -> Result<PendingSave<'_>, WorldError> {
        self.require(pos, Phase::Dirty)?;
        let chunk = self.chunks.get_mut(&pos).unwrap();
        chunk.phase = Phase::Saving;
        Ok(PendingSave(chunk))
    }
}

/// Cancellation, storage errors and unwinding all leave the chunk dirty.
#[must_use]
pub struct PendingSave<'a>(&'a mut Chunk);

impl PendingSave<'_> {
    pub fn chunk(&self) -> &Chunk {
        self.0
    }
    pub fn confirm(self) {
        self.0.phase = Phase::Ready;
    }
}

impl Drop for PendingSave<'_> {
    fn drop(&mut self) {
        if self.0.phase == Phase::Saving {
            self.0.phase = Phase::Dirty;
        }
    }
}
