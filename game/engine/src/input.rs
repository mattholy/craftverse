use crate::Input;
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Debug, PartialEq, Eq)]
pub enum QueueError {
    Inactive,
    Expired,
    Duplicate,
}

#[derive(Default)]
pub(crate) struct Commands(BTreeMap<(u64, u32), Input>);

impl Commands {
    pub fn push(
        &mut self,
        current: u64,
        tick: u64,
        sequence: u32,
        input: Input,
    ) -> Result<(), QueueError> {
        if tick <= current {
            return Err(QueueError::Expired);
        }
        match self.0.entry((tick, sequence)) {
            Entry::Occupied(_) => Err(QueueError::Duplicate),
            Entry::Vacant(slot) => {
                slot.insert(input);
                Ok(())
            }
        }
    }

    pub fn drain_tick(&mut self, tick: u64) -> impl Iterator<Item = Input> {
        std::iter::from_fn(move || {
            let (&(next, _), _) = self.0.first_key_value()?;
            if next != tick {
                return None;
            }
            self.0.pop_first().map(|(_, input)| input)
        })
    }
}
