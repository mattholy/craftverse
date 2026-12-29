use super::{Cell, VOLUME};
use crate::coords::Local;

#[derive(Default)]
pub struct SectionData {
    cells: Option<Box<[Cell]>>,
    occupied: usize,
}

impl SectionData {
    pub fn occupied(&self) -> usize {
        self.occupied
    }

    pub fn get(&self, local: Local) -> Cell {
        self.cells.as_ref().and_then(|cells| cells[local.index()])
    }

    /// Returns the replaced cell.
    pub fn set(&mut self, local: Local, value: Cell) -> Cell {
        let old = self.get(local);
        if old == value {
            return old;
        }
        self.occupied = self.occupied + usize::from(value.is_some()) - usize::from(old.is_some());
        if self.occupied == 0 {
            self.cells = None;
        } else {
            let cells = self
                .cells
                .get_or_insert_with(|| vec![None; VOLUME].into_boxed_slice());
            cells[local.index()] = value;
        }
        old
    }

    pub fn payload_bytes(&self) -> usize {
        self.cells.as_deref().map_or(0, size_of_val)
    }
}
