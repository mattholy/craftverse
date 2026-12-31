use super::Cell;
use crate::coords::{Local, SIDE};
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
    pub(super) fn fill(&mut self, section: i64, opaque: bool) {
        for x in 0..SIDE as u8 {
            for z in 0..SIDE as u8 {
                self.occupied.0.insert(([x, z], section), u16::MAX);
                if opaque {
                    self.opaque.0.insert(([x, z], section), u16::MAX);
                }
            }
        }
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
