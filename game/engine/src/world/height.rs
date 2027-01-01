use super::{Cell, SectionData, WorldError};
use crate::{
    WorldBounds,
    coords::{Local, SIDE, Section},
};
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heights {
    pub surface: Option<i64>,
    pub occluder: Option<i64>,
}

// A 16-bit mask for each populated vertical slice of one XZ column.
// Section Y is the last key component so top queries need only the last entry.
#[derive(Default)]
struct Layers(BTreeMap<([u8; 2], i64), u16>);

impl Layers {
    fn update(&mut self, section: i64, local: Local, present: bool) {
        let [x, y, z] = local.xyz();
        let key = ([x, z], section);
        let bit = 1u16 << y;
        if present {
            *self.0.entry(key).or_default() |= bit;
        } else if let Some(mask) = self.0.get_mut(&key) {
            *mask &= !bit;
            if *mask == 0 {
                self.0.remove(&key);
            }
        }
    }

    fn highest(&self, column: [u8; 2]) -> Option<i64> {
        let (&(_, section), &mask) = self
            .0
            .range((column, i64::MIN)..=(column, i64::MAX))
            .next_back()?;
        Some(section * SIDE + i64::from(mask.ilog2()))
    }
}

#[derive(Default)]
pub(super) struct HeightIndex {
    occupied: Layers,
    opaque: Layers,
}

impl HeightIndex {
    /// Index a new, nonempty section in one pass. Accumulate 16 vertical
    /// bits before touching either tree, even when the palette mixes ores.
    pub(super) fn load(
        &mut self,
        section: Section,
        data: &SectionData,
        bounds: WorldBounds,
    ) -> Result<(), WorldError> {
        let validate = |local| {
            let block = section
                .block(local)
                .ok_or(WorldError::InvalidSection(section))?;
            if !bounds.contains(block) {
                return Err(WorldError::OutOfBounds(block));
            }
            Ok(())
        };
        let mut masks = [[(0u16, 0u16); SIDE as usize]; SIDE as usize];
        if let Some(opaque) = data.full_opacity() {
            for v in [0, SIDE as u8 - 1] {
                validate(Local::new([v; 3]).unwrap())?;
            }
            masks.fill([(u16::MAX, if opaque { u16::MAX } else { 0 }); SIDE as usize]);
        } else {
            for (local, voxel) in data.cells() {
                validate(local)?;
                let [x, y, z] = local.xyz();
                let (used, opaque) = &mut masks[x as usize][z as usize];
                *used |= 1 << y;
                if voxel.opaque {
                    *opaque |= 1 << y;
                }
            }
        }
        for (x, row) in masks.iter().enumerate() {
            for (z, &(used, opaque)) in row.iter().enumerate() {
                let key = ([x as u8, z as u8], section.0[1]);
                if used != 0 {
                    self.occupied.0.insert(key, used);
                }
                if opaque != 0 {
                    self.opaque.0.insert(key, opaque);
                }
            }
        }
        Ok(())
    }

    pub(super) fn clear_above(&self, section: i64) -> bool {
        self.opaque.0.keys().all(|&(_, y)| y < section)
    }

    pub fn update(&mut self, section: i64, local: Local, cell: Cell) {
        self.occupied.update(section, local, cell.is_some());
        self.opaque
            .update(section, local, cell.is_some_and(|v| v.opaque));
    }

    pub fn query(&self, local: Local) -> Heights {
        let [x, _, z] = local.xyz();
        Heights {
            surface: self.occupied.highest([x, z]),
            occluder: self.opaque.highest([x, z]),
        }
    }
}
