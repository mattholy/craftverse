use super::{Cell, VOLUME};
use crate::coords::Local;

#[derive(Default, Clone)]
struct Indices {
    bits: usize,
    words: Vec<u64>,
}

impl Indices {
    fn new(bits: usize) -> Self {
        Self {
            bits,
            words: vec![0; (bits * VOLUME).div_ceil(64)],
        }
    }

    fn get(&self, index: usize) -> usize {
        if self.bits == 0 {
            return 0;
        }
        let bit = index * self.bits;
        let (word, shift) = (bit / 64, bit % 64);
        let mut value = self.words[word] >> shift;
        if shift + self.bits > 64 {
            value |= self.words[word + 1] << (64 - shift);
        }
        (value & ((1 << self.bits) - 1)) as usize
    }

    fn put(&mut self, index: usize, code: usize) {
        if self.bits == 0 {
            return;
        }
        let bit = index * self.bits;
        let (word, shift) = (bit / 64, bit % 64);
        let mask = (1u64 << self.bits) - 1;
        let value = code as u64;
        self.words[word] = (self.words[word] & !(mask << shift)) | (value << shift);
        if shift + self.bits > 64 {
            let spill = 64 - shift;
            self.words[word + 1] = (self.words[word + 1] & !(mask >> spill)) | (value >> spill);
        }
    }
}

#[derive(Default, Clone)]
pub struct SectionData {
    palette: Vec<(Cell, u16)>,
    indices: Indices,
    occupied: usize,
    live: usize,
}

impl SectionData {
    /// Identical to setting all cells individually. The first edit promotes
    /// the single-entry palette through the normal repack path.
    pub fn filled(value: super::Voxel) -> Self {
        Self {
            palette: vec![(Some(value), VOLUME as u16)],
            occupied: VOLUME,
            live: 1,
            indices: Indices::default(),
        }
    }
    pub fn uniform(&self) -> Cell {
        if self.live == 1 && self.occupied == VOLUME {
            self.palette[0].0
        } else {
            None
        }
    }

    // A section of mixed ores can be a solid occluder without having
    // a uniform voxel ID. Ignore unused palette entries left after edits.
    pub(super) fn full_opacity(&self) -> Option<bool> {
        if self.occupied != VOLUME {
            return None;
        }
        let mut live = self.palette.iter().filter(|(_, n)| *n != 0);
        let opaque = live.next()?.0?.opaque;
        live.all(|(cell, _)| cell.is_some_and(|v| v.opaque == opaque))
            .then_some(opaque)
    }

    pub(super) fn contains_any(&self, ids: &std::collections::BTreeSet<super::RuntimeId>) -> bool {
        self.palette
            .iter()
            .any(|(cell, count)| *count > 0 && cell.is_some_and(|v| ids.contains(&v.id)))
    }

    pub fn occupied(&self) -> usize {
        self.occupied
    }
    pub fn bits_per_cell(&self) -> usize {
        self.indices.bits
    }

    pub fn get(&self, local: Local) -> Cell {
        self.palette
            .get(self.indices.get(local.index()))
            .and_then(|entry| entry.0)
    }

    /// Only repack on width transitions. Vacant codes can be reused in between.
    fn repack(&mut self, bits: usize) {
        let mut remap = Vec::with_capacity(self.palette.len());
        let mut compact = Vec::with_capacity(self.live);
        for entry in &self.palette {
            remap.push(compact.len());
            if entry.1 != 0 {
                compact.push(*entry);
            }
        }
        let mut indices = Indices::new(bits);
        // The first ore in solid rock only introduces a second palette
        // entry. All previous indices already have the new buffer's zero code.
        if bits != 0 && self.indices.bits != 0 {
            for i in 0..VOLUME {
                indices.put(i, remap[self.indices.get(i)]);
            }
        }
        self.indices = indices;
        self.palette = compact;
    }

    pub fn set(&mut self, local: Local, value: Cell) -> Cell {
        let old = self.get(local);
        if old == value {
            return old;
        }
        self.occupied = self.occupied + usize::from(value.is_some()) - usize::from(old.is_some());
        if self.occupied == 0 {
            *self = Self::default();
            return old;
        }
        if self.palette.is_empty() {
            self.palette.push((None, VOLUME as u16));
            self.live = 1;
        }
        let index = local.index();
        let prev = self.indices.get(index);
        self.palette[prev].1 -= 1;
        if self.palette[prev].1 == 0 {
            self.live -= 1;
        }
        let code = self
            .palette
            .iter()
            .position(|&(cell, count)| count != 0 && cell == value)
            .or_else(|| self.palette.iter().position(|e| e.1 == 0))
            .unwrap_or_else(|| {
                self.palette.push((value, 0));
                self.palette.len() - 1
            });
        if self.palette[code].1 == 0 {
            self.palette[code].0 = value;
            self.live += 1;
        }
        self.palette[code].1 += 1;
        let bits = self.live.next_power_of_two().ilog2() as usize;
        if bits > self.indices.bits {
            // Growth only occurs with a full palette, so no codes move.
            self.repack(bits);
        }
        self.indices.put(index, code);
        if bits < self.indices.bits {
            self.repack(bits);
        }
        old
    }

    pub fn payload_bytes(&self) -> usize {
        self.indices.words.capacity() * size_of::<u64>()
            + self.palette.capacity() * size_of::<(Cell, u16)>()
    }

    /// Scan a supplied section once on import, never the gaps between sections.
    pub fn cells(&self) -> impl Iterator<Item = (Local, super::Voxel)> + '_ {
        const WIDTH: usize = super::SIDE as usize;
        (0..VOLUME).filter_map(|index| {
            let local = Local::new([
                (index % WIDTH) as u8,
                (index / (WIDTH * WIDTH)) as u8,
                ((index / WIDTH) % WIDTH) as u8,
            ])
            .unwrap();
            self.get(local).map(|voxel| (local, voxel))
        })
    }
}
