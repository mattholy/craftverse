use super::{Cell, Change, Commit, Revision, SectionData};
use super::{Heights, height::HeightIndex};
use crate::{
    WorldBounds,
    coords::{Block, Section},
};
use std::{collections::BTreeMap, sync::Arc};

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
    RevisionExhausted(ChunkPos),
    InvalidSection(Section),
    WrongPhase(ChunkPos, Phase),
    StaleGeneration(ChunkPos),
}

/// Identity is local to a single request, including across world replacement.
#[derive(Clone, Debug)]
pub struct Generation {
    pos: ChunkPos,
    id: Arc<()>,
}

impl Generation {
    pub fn pos(&self) -> ChunkPos {
        self.pos
    }
}

pub struct Chunk {
    pending: Option<Arc<()>>,
    phase: Phase,
    revision: u64,
    heights: HeightIndex,
    sections: BTreeMap<i64, SectionData>,
}

impl Chunk {
    pub fn section(&self, y: i64) -> Option<&SectionData> {
        self.sections.get(&y)
    }
    pub(crate) fn clear_above(&self, y: i64) -> bool {
        self.heights.clear_above(y)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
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
        self.heights.update(y, local, value);
        if data.occupied() == 0 {
            self.sections.remove(&y);
        }
        self.phase = Phase::Dirty;
    }
}

#[derive(Default)]
pub struct World {
    terrain: Option<crate::terrain::Generator>,
    bounds: WorldBounds,
    chunks: BTreeMap<ChunkPos, Chunk>,
}

impl World {
    pub fn new(bounds: WorldBounds) -> Self {
        Self {
            bounds,
            terrain: None,
            chunks: BTreeMap::new(),
        }
    }

    /// Lock the complete generator recipe at world creation or restore.
    pub fn with_terrain(bounds: WorldBounds, generator: crate::terrain::Generator) -> Self {
        Self {
            terrain: Some(generator),
            ..Self::new(bounds)
        }
    }

    pub fn terrain(&self) -> Option<&crate::terrain::Generator> {
        self.terrain.as_ref()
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

    pub fn request(&mut self, pos: ChunkPos) -> Result<Generation, WorldError> {
        self.require(pos, Phase::Unloaded)?;
        let id = Arc::new(());
        self.chunks.insert(
            pos,
            Chunk {
                pending: Some(id.clone()),
                phase: Phase::Requested,
                revision: 0,
                heights: HeightIndex::default(),
                sections: BTreeMap::new(),
            },
        );
        Ok(Generation { pos, id })
    }

    fn pending(&self, generation: &Generation) -> Result<ChunkPos, WorldError> {
        let pos = generation.pos;
        self.chunks
            .get(&pos)
            .and_then(|chunk| chunk.pending.as_ref())
            .filter(|id| Arc::ptr_eq(id, &generation.id))
            .map(|_| pos)
            .ok_or(WorldError::StaleGeneration(pos))
    }

    /// Only requested or generating chunks carry a pending identity.
    pub fn cancel_generation(&mut self, generation: &Generation) -> Result<(), WorldError> {
        let pos = self.pending(generation)?;
        self.chunks.remove(&pos);
        Ok(())
    }

    pub fn begin_generation(&mut self, generation: &Generation) -> Result<(), WorldError> {
        let pos = self.pending(generation)?;
        self.require(pos, Phase::Requested)?;
        self.chunks.get_mut(&pos).unwrap().phase = Phase::Generating;
        Ok(())
    }

    pub fn finish_generation(&mut self, generation: &Generation) -> Result<(), WorldError> {
        self.load_sections(generation, 0, [])
    }

    /// Supply the nonempty sections of a generated or restored chunk in any order.
    /// Missing heights in this complete snapshot represent air.
    pub fn load_sections(
        &mut self,
        generation: &Generation,
        revision: u64,
        source: impl IntoIterator<Item = (i64, SectionData)>,
    ) -> Result<(), WorldError> {
        let pos = self.pending(generation)?;
        self.require(pos, Phase::Generating)?;
        let mut sections = BTreeMap::new();
        let mut heights = HeightIndex::default();
        for (y, data) in source {
            if data.occupied() == 0 {
                continue;
            }
            let section = Section([pos.0, y, pos.1]);
            if sections.contains_key(&y) {
                return Err(WorldError::InvalidSection(section));
            }
            if let Some(cell) = data.uniform() {
                for v in [0, crate::coords::SIDE as u8 - 1] {
                    let block = section
                        .block(crate::coords::Local::new([v; 3]).unwrap())
                        .ok_or(WorldError::InvalidSection(section))?;
                    if !self.bounds.contains(block) {
                        return Err(WorldError::OutOfBounds(block));
                    }
                }
                heights.fill(y, cell.opaque);
                sections.insert(y, data);
                continue;
            }
            for (local, voxel) in data.cells() {
                let block = section
                    .block(local)
                    .ok_or(WorldError::InvalidSection(section))?;
                if !self.bounds.contains(block) {
                    return Err(WorldError::OutOfBounds(block));
                }
                heights.update(y, local, Some(voxel));
            }
            sections.insert(y, data);
        }
        self.chunks.insert(
            pos,
            Chunk {
                pending: None,
                phase: Phase::Ready,
                revision,
                heights,
                sections,
            },
        );
        Ok(())
    }

    /// Inclusive range of signed vertical section indices.
    pub fn residency(&self, range: std::ops::RangeInclusive<i64>) -> super::Residency {
        let mut stats = super::Residency::default();
        if range.is_empty() {
            return stats;
        }
        for chunk in self.chunks.values() {
            for (_, data) in chunk.sections.range(range.clone()) {
                stats.sections += 1;
                stats.occupied += data.occupied();
                stats.payload_bytes += data.payload_bytes();
            }
        }
        stats
    }

    pub fn unload(&mut self, pos: ChunkPos) -> Result<(), WorldError> {
        self.require(pos, Phase::Ready)?;
        self.chunks.remove(&pos);
        Ok(())
    }

    pub fn heights(&self, x: i64, z: i64) -> Result<Heights, WorldError> {
        let block = Block([x, self.bounds.heights().start, z]);
        Ok(self.readable(block)?.heights.query(block.split().1))
    }

    /// Direct light only. Lateral propagation belongs to the lighting system.
    pub fn sees_sky(&self, block: Block) -> Result<bool, WorldError> {
        let [x, y, z] = block.0;
        if !self.bounds.contains(block) {
            return Err(WorldError::OutOfBounds(block));
        }
        Ok(self.heights(x, z)?.occluder.is_none_or(|top| y > top))
    }

    pub fn get(&self, block: Block) -> Result<Cell, WorldError> {
        Ok(self.readable(block)?.get(block))
    }

    fn readable(&self, block: Block) -> Result<&Chunk, WorldError> {
        if !self.bounds.contains(block) {
            return Err(WorldError::OutOfBounds(block));
        }
        let pos = ChunkPos::from(block);
        self.chunk(pos)
    }

    pub fn chunk(&self, pos: ChunkPos) -> Result<&Chunk, WorldError> {
        match self.phase(pos) {
            Phase::Ready | Phase::Dirty => Ok(&self.chunks[&pos]),
            phase => Err(WorldError::WrongPhase(pos, phase)),
        }
    }

    pub fn revision(&self, pos: ChunkPos) -> Option<u64> {
        self.chunks.get(&pos).map(Chunk::revision)
    }

    pub fn set(&mut self, block: Block, value: Cell) -> Result<Cell, WorldError> {
        let commit = self.edit([(block, value)])?;
        Ok(commit.changes.get(&block).map_or(value, |c| c.before))
    }

    /// Last write wins. Complete all fallible validation before touching live chunks.
    pub fn edit(
        &mut self,
        edits: impl IntoIterator<Item = (Block, Cell)>,
    ) -> Result<Commit, WorldError> {
        let mut commit = Commit::default();
        for (block, after) in edits {
            let before = self.get(block)?;
            if before == after {
                commit.changes.remove(&block);
            } else {
                commit.changes.insert(block, Change { before, after });
            }
        }
        for &block in commit.changes.keys() {
            let pos = ChunkPos::from(block);
            let base = self.chunks[&pos].revision;
            let current = base
                .checked_add(1)
                .ok_or(WorldError::RevisionExhausted(pos))?;
            commit.revisions.insert(pos, Revision { base, current });
            super::edit::invalidate(&mut commit.affected, self.bounds, block);
        }
        for (&block, change) in &commit.changes {
            self.chunks
                .get_mut(&block.into())
                .unwrap()
                .put(block, change.after);
        }
        for (&pos, revision) in &commit.revisions {
            self.chunks.get_mut(&pos).unwrap().revision = revision.current;
        }
        Ok(commit)
    }

    pub(crate) fn modified(&self) -> impl Iterator<Item = (ChunkPos, u64)> + '_ {
        self.chunks
            .iter()
            .filter(|(_, c)| c.revision > 0)
            .map(|(&pos, c)| (pos, c.revision))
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
