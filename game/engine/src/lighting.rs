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

// Corresponding cells on touching section faces, in the same order.
fn border(face: Face) -> impl Iterator<Item = (Local, Local)> {
    let [a, b] = face.plane();
    let normal = face.normal();
    let last = SIDE as u8 - 1;
    (0..SIDE as u8).flat_map(move |u| {
        (0..SIDE as u8).map(move |v| {
            let local = |sign| {
                let mut xyz = normal.map(|d| if d == sign { last } else { 0 });
                xyz[a] = u;
                xyz[b] = v;
                Local::new(xyz).unwrap()
            };
            (local(1), local(-1))
        })
    })
}

fn adjacent(section: Section, face: Face) -> Section {
    let n = face.normal();
    Section(std::array::from_fn(|j| section.0[j] + n[j]))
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

// Streaming usually attaches complete, already validated sections. Reuse the
// section palette and read the sky cutoff once per column. Keep the general
// path for missing chunks, empty sections and partly out-of-world slices.
fn streamed_seed(world: &World, section: Section) -> Result<Box<[Sample]>, WorldError> {
    let [x, y, z] = section.0;
    let Ok(chunk) = world.chunk(ChunkPos(x, z)) else {
        return seed(world, section);
    };
    let Some(voxels) = chunk.section(y) else {
        return seed(world, section);
    };
    let uniform = voxels.uniform();
    // A single uninterrupted opaque layer anywhere above the section
    // suffices, even when that layer itself is outside the active set.
    let sealed = uniform.is_some_and(|v| v.opaque)
        || chunk
            .sections()
            .any(|(sy, cells)| sy > y && cells.uniform().is_some_and(|v| v.opaque));
    let direct = |cell: Cell, sky| {
        let source = Light::source(cell, sky);
        Sample {
            source,
            light: source,
            opaque: cell.is_some_and(|v| v.opaque),
            valid: true,
            queued: false,
        }
    };
    if let Some(v) = uniform
        && (sealed || chunk.clear_above(y))
    {
        return Ok(vec![direct(Some(v), !sealed); VOLUME].into_boxed_slice());
    }
    // load_sections validates occupied cells, so both corners of a stored
    // section have representable coordinates, but may be outside its bounds.
    let corner = |v| section.block(Local::new([v; 3]).unwrap()).unwrap();
    let origin = corner(0);
    if world.get(origin).is_err() || world.get(corner(SIDE as u8 - 1)).is_err() {
        return seed(world, section);
    }
    let [x0, y0, z0] = origin.0;
    let mut data = vec![Sample::default(); VOLUME].into_boxed_slice();
    for dz in 0..SIDE as u8 {
        for dx in 0..SIDE as u8 {
            let top = if sealed {
                Some(i64::MAX)
            } else {
                world
                    .heights(x0 + i64::from(dx), z0 + i64::from(dz))?
                    .occluder
            };
            for dy in 0..SIDE as u8 {
                let local = Local::new([dx, dy, dz]).unwrap();
                let sky = top.is_none_or(|h| y0 + i64::from(dy) > h);
                data[local.index()] = direct(voxels.get(local), sky);
            }
        }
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
        let mut data = streamed_seed(world, section)?;
        let mut queue = VecDeque::new();
        // Adding a section can only increase the existing fixed point. Start
        // at the direct sources and queue just the receivers of brighter
        // neighbours. Uniform light has no such edges inside the section.
        if data.iter().any(|s| s.light != data[0].light) {
            for (block, local) in positions(section) {
                let sample = data[local.index()];
                if sample.valid
                    && !sample.opaque
                    && neighbors(block).any(|other| {
                        let (s, l) = other.split();
                        s == section && sample.receives(data[l.index()].light)
                    })
                {
                    data[local.index()].enqueue(&mut queue, block);
                }
            }
        }
        for face in Face::ALL {
            let next = adjacent(section, face);
            let Some(samples) = self.sections.get_mut(&next) else {
                continue;
            };
            for (inside, outside) in border(face) {
                let here = &mut data[inside.index()];
                let other = &mut samples[outside.index()];
                if here.receives(other.light) {
                    here.enqueue(&mut queue, section.block(inside).unwrap());
                }
                if other.receives(here.light) {
                    other.enqueue(&mut queue, next.block(outside).unwrap());
                }
            }
        }
        self.sections.insert(section, data);
        self.relax(queue);
        Ok(())
    }

    /// Detach before forgetting a streamed section. Only adjacent cells can
    /// have depended directly on the discarded values.
    pub fn deactivate(&mut self, section: Section) {
        let Some(removed) = self.sections.remove(&section) else {
            return;
        };
        let mut queue = VecDeque::new();
        for face in Face::ALL {
            let next = adjacent(section, face);
            let Some(samples) = self.sections.get_mut(&next) else {
                continue;
            };
            for (inside, outside) in border(face) {
                let sample = &mut samples[outside.index()];
                if !sample.valid || sample.opaque || sample.light == sample.source {
                    continue;
                }
                // Losing a weaker neighbour cannot change either channel.
                let old = removed[inside.index()].light;
                if old.sky > sample.light.sky || old.local > sample.light.local {
                    sample.enqueue(&mut queue, next.block(outside).unwrap());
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
    fn receives(&self, other: Light) -> bool {
        self.valid
            && !self.opaque
            && (other.sky.saturating_sub(1) > self.light.sky
                || other.local.saturating_sub(1) > self.light.local)
    }

    fn enqueue(&mut self, queue: &mut VecDeque<Block>, block: Block) {
        if !self.queued {
            self.queued = true;
            queue.push_back(block);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        WorldBounds,
        registry::{BlockState, Brightness, Facing, Registry, StableId},
        world::{SectionData, Voxel},
    };

    fn voxel(opaque: bool, level: u8) -> Voxel {
        let id = StableId::try_from("test:block:mineral".to_owned()).unwrap();
        let (_, ids) = Registry::default().palette(&[id]).unwrap();
        Voxel {
            id: ids[0],
            state: Some(BlockState {
                facing: Facing::Up,
                brightness: Brightness::try_from(level).unwrap(),
            }),
            opaque,
        }
    }

    fn load(world: &mut World, x: i64, layers: impl IntoIterator<Item = (i64, SectionData)>) {
        let ticket = world.request(ChunkPos(x, 0)).unwrap();
        world.begin_generation(&ticket).unwrap();
        world.load_sections(&ticket, 0, layers).unwrap();
    }

    fn check(field: &Lighting, world: &World) {
        let flood = Lighting::rebuild(world, field.sections.keys().copied()).unwrap();
        for (section, actual) in &field.sections {
            for (b, local) in positions(*section) {
                let i = local.index();
                assert_eq!(actual[i], flood.sections[section][i], "{b:?}");
            }
        }
    }

    #[test]
    fn streamed_sealed_rock_and_luminous_pools_match_full_flood() {
        let rock = voxel(true, 0);
        let lava = voxel(false, 12);
        let torch = voxel(true, 15);
        let mut world = World::new(WorldBounds::new(-512, 1536).unwrap());
        let roof = SectionData::filled(rock);
        let mut mixed = SectionData::default();
        mixed.set(Local::new([7, 8, 8]).unwrap(), Some(torch));
        mixed.set(Local::new([0, 8, 8]).unwrap(), Some(voxel(false, 4)));
        load(&mut world, 1, [(0, mixed), (95, roof.clone())]);
        load(
            &mut world,
            0,
            [
                (-1, SectionData::filled(rock)),
                (0, SectionData::filled(lava)),
                (95, roof),
            ],
        );
        load(&mut world, -1, [(0, SectionData::filled(torch))]);
        let mut lights = Lighting::default();
        let pool = Section([0, 0, 0]);
        let west = Section([-1, 0, 0]);
        for section in [Section([1, 0, 0]), west, pool, Section([0, -1, 0]), pool] {
            lights.activate(&world, section).unwrap();
            check(&lights, &world);
        }
        assert_eq!(lights.get(Block([0, 8, 8])).unwrap().local, 14);
        assert_eq!(lights.get(Block([16, 8, 8])).unwrap().local, 11);
        lights.unload(ChunkPos(-1, 0));
        world.unload(ChunkPos(-1, 0)).unwrap();
        assert_eq!(lights.get(Block([0, 8, 8])).unwrap().local, 12);
        check(&lights, &world);
        for (b, cell) in [
            (Block([15, 8, 8]), Some(rock)),
            (Block([15, 8, 8]), Some(lava)),
            (Block([8, -1, 8]), None),
            (Block([23, 8, 8]), None),
        ] {
            let commit = world.edit([(b, cell)]).unwrap();
            lights.apply(&world, &commit).unwrap();
            check(&lights, &world);
        }
        lights.deactivate(pool);
        check(&lights, &world);
        lights.activate(&world, pool).unwrap();
        check(&lights, &world);
    }

    #[test]
    fn streamed_partial_sky_uses_full_columns_and_world_limits() {
        let mut world = World::new(WorldBounds::new(-5, 91).unwrap());
        let mut canopy = SectionData::default();
        let rock = voxel(true, 0);
        canopy.set(Local::new([5, 2, 5]).unwrap(), Some(rock));
        let mut bottom = SectionData::default();
        bottom.set(Local::new([5, 11, 5]).unwrap(), Some(rock));
        let mut layers = SectionData::filled(voxel(false, 3));
        layers.set(Local::new([2, 3, 3]).unwrap(), Some(rock));
        load(&mut world, 0, [(-1, bottom), (0, layers), (5, canopy)]);
        let mut lights = Lighting::default();
        for y in [-1, 0, 5] {
            lights.activate(&world, Section([0, y, 0])).unwrap();
            check(&lights, &world);
        }
        assert_eq!(lights.get(Block([5, 7, 5])).unwrap().sky, 14);
        assert!(lights.get(Block([0, -6, 0])).is_none());
        assert!(lights.get(Block([0, 91, 0])).is_none());
        let commit = world.edit([(Block([5, 82, 5]), None)]).unwrap();
        lights.apply(&world, &commit).unwrap();
        assert_eq!(lights.get(Block([5, 7, 5])).unwrap().sky, 15);
        check(&lights, &world);
    }
}
