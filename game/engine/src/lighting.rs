//! Rebuildable, per-world light cache. Only explicitly active sections transmit light.
//! Direct sky uses the complete chunk's height index, including inactive sections.
use crate::{
    coords::{Block, Local, SIDE, Section},
    mesh::Face,
    world::{Cell, VOLUME, World, WorldError},
};
use std::collections::{BTreeMap, VecDeque};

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
        data[local.index()] = Sample {
            light: Light::source(cell, world.sees_sky(block)?),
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
