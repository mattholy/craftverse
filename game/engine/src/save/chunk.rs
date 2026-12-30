use super::{Error, checksum};
use crate::{
    coords::{Local, SIDE},
    registry::{BlockState, RuntimeId},
    world::{ChunkPos, Generation, SectionData, VOLUME, Voxel, World},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Sections = BTreeMap<i64, SectionData>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Delta,
    Full,
}

// Slot in the enclosing DimensionInfo, state, opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Tile(u32, Option<BlockState>, bool);

impl Tile {
    fn save(v: Voxel) -> Self {
        Self(v.id.index(), v.state, v.opaque)
    }

    fn restore(self, slots: &[RuntimeId]) -> Result<Voxel, Error> {
        let id = *slots.get(self.0 as usize).ok_or(Error::Invalid)?;
        Ok(Voxel {
            id,
            state: self.1,
            opaque: self.2,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Run(u16, u16, Tile);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Payload {
    // Missing sections and gaps between runs are air.
    Full(Vec<(i64, Vec<Run>)>),
    // Missing entries retain generated terrain. None is an explicit dig.
    Delta {
        base: u64,
        edits: Vec<(i64, u16, Option<Tile>)>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChunkImage {
    pos: [i64; 2],
    revision: u64,
    payload: Payload,
}

fn local(i: usize) -> Local {
    let w = SIDE as usize;
    Local::new([(i % w) as u8, (i / (w * w)) as u8, (i / w % w) as u8]).unwrap()
}

fn runs(data: &SectionData) -> Vec<Run> {
    let mut result: Vec<Run> = Vec::new();
    for (at, v) in data.cells() {
        let index = at.index() as u16;
        let tile = Tile::save(v);
        if let Some(Run(start, len, prev)) = result.last_mut()
            && *start + *len == index
            && *prev == tile
        {
            *len += 1;
        } else {
            result.push(Run(index, 1, tile));
        }
    }
    result
}

// Compare the complete generated base in *saved* slot order, even after remapping.
fn fingerprint(base: &Sections, remap: Option<&[RuntimeId]>) -> Result<u64, Error> {
    let inverse = remap.map(|ids| {
        ids.iter()
            .enumerate()
            .map(|(i, id)| (id.index(), i as u32))
            .collect::<BTreeMap<_, _>>()
    });
    let mut bytes = Vec::new();
    for (&y, data) in base {
        if data.occupied() == 0 {
            continue;
        }
        let mut spans = runs(data);
        if let Some(slots) = &inverse {
            for Run(_, _, tile) in &mut spans {
                tile.0 = *slots.get(&tile.0).ok_or(Error::Invalid)?;
            }
        }
        serde_json::to_writer(&mut bytes, &(y, spans)).map_err(|_| Error::Invalid)?;
    }
    Ok(checksum(&bytes))
}

impl ChunkImage {
    /// Supply the complete unedited terrain using the same palette as the live chunk.
    /// Full snapshots ignore the base.
    pub fn capture(
        world: &World,
        pos: ChunkPos,
        encoding: Encoding,
        base: &Sections,
    ) -> Result<Self, Error> {
        let chunk = world.chunk(pos).map_err(|_| Error::Invalid)?;
        let payload = match encoding {
            Encoding::Full => Payload::Full(chunk.sections().map(|(y, s)| (y, runs(s))).collect()),
            Encoding::Delta => {
                let current: BTreeMap<_, _> = chunk.sections().collect();
                let heights: BTreeSet<_> = current.keys().chain(base.keys()).copied().collect();
                let mut edits = Vec::new();
                for y in heights {
                    let before = base.get(&y);
                    let after = current.get(&y);
                    for i in 0..VOLUME {
                        let at = local(i);
                        let cell = after.and_then(|s| s.get(at));
                        if cell != before.and_then(|s| s.get(at)) {
                            edits.push((y, i as u16, cell.map(Tile::save)));
                        }
                    }
                }
                Payload::Delta {
                    base: fingerprint(base, None)?,
                    edits,
                }
            }
        };
        Ok(Self {
            pos: [pos.0, pos.1],
            revision: chunk.revision(),
            payload,
        })
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    pub(super) fn valid_slots(&self, len: usize) -> bool {
        let valid = |v: &Tile| (v.0 as usize) < len;
        match &self.payload {
            Payload::Full(layers) => layers
                .iter()
                .all(|(_, spans)| spans.iter().all(|run| valid(&run.2))),
            Payload::Delta { edits, .. } => {
                edits.iter().all(|(_, _, v)| v.as_ref().is_none_or(valid))
            }
        }
    }

    pub fn pos(&self) -> ChunkPos {
        ChunkPos(self.pos[0], self.pos[1])
    }
    pub fn encoding(&self) -> Encoding {
        match self.payload {
            Payload::Delta { .. } => Encoding::Delta,
            Payload::Full(_) => Encoding::Full,
        }
    }

    /// Validate before publishing into a generating chunk. The host obtains slots
    /// from Registry::palette and regenerates the base only for deltas.
    pub fn load(
        &self,
        world: &mut World,
        generation: &Generation,
        slots: &[RuntimeId],
        base: &Sections,
    ) -> Result<(), Error> {
        let pos = self.pos();
        if generation.pos() != pos
            || pos.0.checked_mul(SIDE).is_none()
            || pos.1.checked_mul(SIDE).is_none()
        {
            return Err(Error::Invalid);
        }
        let mut sections = Sections::new();
        match &self.payload {
            Payload::Full(layers) => {
                for (y, spans) in layers {
                    if spans.is_empty() || sections.contains_key(y) {
                        return Err(Error::Invalid);
                    }
                    let mut data = SectionData::default();
                    let mut end = 0;
                    for &Run(start, len, tile) in spans {
                        let start = usize::from(start);
                        if start < end || len == 0 {
                            return Err(Error::Invalid);
                        }
                        end = start + usize::from(len);
                        if end > VOLUME {
                            return Err(Error::Invalid);
                        }
                        let voxel = tile.restore(slots)?;
                        for i in start..end {
                            data.set(local(i), Some(voxel));
                        }
                    }
                    sections.insert(*y, data);
                }
            }
            Payload::Delta {
                base: expected,
                edits,
            } => {
                if fingerprint(base, Some(slots))? != *expected {
                    return Err(Error::Invalid);
                }
                sections.clone_from(base);
                let mut previous = None;
                for &(y, i, tile) in edits {
                    if previous.is_some_and(|p| p >= (y, i)) || usize::from(i) >= VOLUME {
                        return Err(Error::Invalid);
                    }
                    previous = Some((y, i));
                    let value = tile.map(|t| t.restore(slots)).transpose()?;
                    if sections.entry(y).or_default().set(local(i.into()), value) == value {
                        return Err(Error::Invalid);
                    }
                }
            }
        }
        world
            .load_sections(generation, self.revision, sections)
            .map_err(|_| Error::Invalid)
    }
}
