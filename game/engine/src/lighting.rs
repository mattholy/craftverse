//! Rebuildable, per-world light cache. Only explicitly active sections transmit light.
//! Direct sky uses the complete chunk's height index, including inactive sections.
use crate::{
    coords::{Block, Local, SIDE, Section},
    mesh::Face,
    world::{Cell, ChunkPos, Commit, VOLUME, World, WorldError},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Light {
    pub sky: u8,
    pub local: u8,
}

impl Light {
    fn source(cell: Cell, sky: bool) -> Self {
        Self {
            sky: if sky { 15 } else { 0 },
            local: cell
                .and_then(|v| v.state)
                .map_or(0, |s| s.brightness.level()),
        }
    }

    fn receive(&mut self, other: Self) {
        self.sky = self.sky.max(other.sky.saturating_sub(1));
        self.local = self.local.max(other.local.saturating_sub(1));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sample {
    light: Light,
    source: Light,
    queued: bool,
    opaque: bool,
    valid: bool,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Lighting {
    sections: BTreeMap<Section, Box<[Sample]>>,
}

fn neighbors(block: Block) -> impl Iterator<Item = Block> {
    Face::ALL.into_iter().filter_map(move |f| f.neighbor(block))
}

fn positions(section: Section) -> impl Iterator<Item = (Block, Local)> {
    (0..VOLUME).filter_map(move |i| {
        let side = SIDE as usize;
        let local = Local::new([
            (i % side) as u8,
            (i / side / side) as u8,
            (i / side % side) as u8,
        ])?;
        Some((section.block(local)?, local))
    })
}

fn seed(world: &World, section: Section) -> Result<Box<[Sample]>, WorldError> {
    let mut data = vec![Sample::default(); VOLUME].into_boxed_slice();
    let mut valid = false;
    for (block, local) in positions(section) {
        let cell = match world.get(block) {
            Err(WorldError::OutOfBounds(_)) => continue,
            other => other?,
        };
        valid = true;
        let source = Light::source(cell, world.sees_sky(block)?);
        data[local.index()] = Sample {
            source,
            light: source,
            queued: false,
            opaque: cell.is_some_and(|v| v.opaque),
            valid: true,
        };
    }
    if !valid {
        return Err(WorldError::InvalidSection(section));
    }
    Ok(data)
}

impl Lighting {
    /// Flood from all direct sky and emissive cells. Opaque sources can emit
    /// outwards but never transmit incoming light.
    pub fn rebuild(
        world: &World,
        active: impl IntoIterator<Item = Section>,
    ) -> Result<Self, WorldError> {
        let mut field = Self::default();
        let mut queue = VecDeque::new();
        for section in active {
            let data = seed(world, section)?;
            for (block, local) in positions(section) {
                if data[local.index()].light != Light::default() {
                    queue.push_back(block);
                }
            }
            field.sections.insert(section, data);
        }
        while let Some(block) = queue.pop_front() {
            let light = field.get(block).unwrap();
            for next in neighbors(block) {
                if let Some(sample) = field.sample_mut(next)
                    && !sample.opaque
                {
                    let old = sample.light;
                    sample.light.receive(light);
                    if old != sample.light {
                        queue.push_back(next);
                    }
                }
            }
        }
        Ok(field)
    }

    fn sample_mut(&mut self, block: Block) -> Option<&mut Sample> {
        let (section, local) = block.split();
        let sample = &mut self.sections.get_mut(&section)?[local.index()];
        sample.valid.then_some(sample)
    }

    /// None distinguishes a missing section or outside-world cell from darkness.
    pub fn get(&self, block: Block) -> Option<Light> {
        let (section, local) = block.split();
        let sample = self.sections.get(&section)?[local.index()];
        sample.valid.then_some(sample.light)
    }
}

impl Lighting {
    /// Apply each committed edit once, in world order. An opacity change can
    /// move the sky cutoff even when the edited section itself is inactive.
    pub fn apply(&mut self, world: &World, commit: &Commit) -> Result<usize, WorldError> {
        let mut queue = VecDeque::new();
        let mut columns = BTreeSet::new();
        for (&block, change) in &commit.changes {
            let opaque = |cell: Cell| cell.is_some_and(|v| v.opaque);
            if opaque(change.before) != opaque(change.after) {
                let [x, _, z] = block.0;
                columns.insert((x, z));
            }
        }
        // Resolve fallible world reads before changing the cache.
        let heights = columns
            .into_iter()
            .map(|(x, z)| Ok(((x, z), world.heights(x, z)?.occluder)))
            .collect::<Result<Vec<_>, WorldError>>()?;
        for (&block, change) in &commit.changes {
            if let Some(sample) = self.sample_mut(block) {
                sample.opaque = change.after.is_some_and(|v| v.opaque);
                sample.source.local = Light::source(change.after, false).local;
                self.enqueue(&mut queue, block);
            }
        }
        for ((x, z), top) in heights {
            let ChunkPos(cx, cz) = ChunkPos::from(Block([x, 0, z]));
            for (&section, data) in &mut self.sections {
                if section.0[0] != cx || section.0[2] != cz {
                    continue;
                }
                for dy in 0..SIDE {
                    let block = Block([x, section.0[1] * SIDE + dy, z]);
                    let sample = &mut data[block.split().1.index()];
                    let sky = if top.is_none_or(|y| block.0[1] > y) {
                        15
                    } else {
                        0
                    };
                    if sample.valid && sample.source.sky != sky {
                        sample.source.sky = sky;
                        sample.enqueue(&mut queue, block);
                    }
                }
            }
        }
        Ok(self.relax(queue))
    }

    /// Attach fresh data after streaming in a section. Repeated attachment is a no-op.
    pub fn activate(&mut self, world: &World, section: Section) -> Result<(), WorldError> {
        if self.sections.contains_key(&section) {
            return Ok(());
        }
        let mut data = seed(world, section)?;
        let mut queue = VecDeque::new();
        for (block, local) in positions(section) {
            let sample = &mut data[local.index()];
            if sample.valid {
                sample.light = Light::default();
                sample.enqueue(&mut queue, block);
            }
        }
        self.sections.insert(section, data);
        self.relax(queue);
        Ok(())
    }

    /// Detach before forgetting a streamed section. Only adjacent cells can
    /// have depended directly on the discarded values.
    pub fn deactivate(&mut self, section: Section) {
        if self.sections.remove(&section).is_none() {
            return;
        }
        let mut queue = VecDeque::new();
        for (block, local) in positions(section) {
            if local
                .xyz()
                .iter()
                .any(|&n| n == 0 || i64::from(n) == SIDE - 1)
            {
                for next in neighbors(block).filter(|n| n.split().0 != section) {
                    self.enqueue(&mut queue, next);
                }
            }
        }
        self.relax(queue);
    }

    pub fn unload(&mut self, pos: ChunkPos) {
        let removed: Vec<_> = self
            .sections
            .keys()
            .copied()
            .filter(|s| s.0[0] == pos.0 && s.0[2] == pos.1)
            .collect();
        for section in removed {
            self.deactivate(section);
        }
    }

    fn enqueue(&mut self, queue: &mut VecDeque<Block>, block: Block) {
        if let Some(sample) = self.sample_mut(block) {
            sample.enqueue(queue, block);
        }
    }

    // Each edge loses at least one level, so a cycle cannot sustain light
    // after a source disappears. Re-evaluate both channels until stable.
    fn relax(&mut self, mut queue: VecDeque<Block>) -> usize {
        let mut visited = 0;
        while let Some(block) = queue.pop_front() {
            visited += 1;
            let sample = self.sample_mut(block).unwrap();
            sample.queued = false;
            let old = sample.light;
            let mut light = sample.source;
            if !sample.opaque {
                for neighbor in neighbors(block).filter_map(|next| self.get(next)) {
                    light.receive(neighbor);
                }
            }
            if light != old {
                self.sample_mut(block).unwrap().light = light;
                for next in neighbors(block) {
                    self.enqueue(&mut queue, next);
                }
            }
        }
        visited
    }
}

impl Sample {
    fn enqueue(&mut self, queue: &mut VecDeque<Block>, block: Block) {
        if !self.queued {
            self.queued = true;
            queue.push_back(block);
        }
    }
}
