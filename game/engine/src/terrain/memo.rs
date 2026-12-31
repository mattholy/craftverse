//! Direct-mapped per-worker caches for immutable, coordinate-only samples.
//! A collision is a miss. Never retain a borrow during a nested sampler call.
use super::Generator;
use std::cell::RefCell;
type Entry<T> = Option<(Generator, i64, i64, T)>;
pub(super) struct Grid<T>(RefCell<Vec<Entry<T>>>);
impl<T: Copy> Grid<T> {
    pub fn new(size: usize) -> Self {
        assert!(size.is_power_of_two());
        Self(RefCell::new(vec![None; size]))
    }
    pub fn get(&self, g: &Generator, x: i64, z: i64, build: impl FnOnce() -> T) -> T {
        let cells = self.0.borrow();
        let hash = (x as u64).wrapping_mul(0x9e3779b97f4a7c15)
            ^ (z as u64).wrapping_mul(0xd6e8feb86659fd93);
        let index = (hash >> 32) as usize & (cells.len() - 1);
        if let Some((key, u, v, t)) = cells[index]
            && (x, z) == (u, v)
            && key == *g
        {
            return t;
        }
        drop(cells);
        let t = build();
        self.0.borrow_mut()[index] = Some((*g, x, z, t));
        t
    }
}
