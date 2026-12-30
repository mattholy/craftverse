use super::{Fault, Locked};
use crate::save::Extension;
use serde::{Deserialize, Serialize};

pub(super) type Slots = [i64; 16];

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    owner: Locked,
    slots: Slots,
}

/// One per world. The guest never supplies a package identifier.
/// Keep records in stable package order for byte-identical saves.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PrivateState(Vec<Record>);

impl PrivateState {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn valid(&self, installed: &[Extension]) -> bool {
        self.0.len() <= installed.len()
            && self
                .0
                .windows(2)
                .all(|pair| pair[0].owner.id < pair[1].owner.id)
            && self.0.iter().all(|record| {
                let owner = &record.owner;
                owner.gameplay
                    && !owner.source.trim().is_empty()
                    && installed.iter().any(|ext| {
                        ext.namespace == owner.id
                            && ext.version == owner.version
                            && ext.digest == owner.digest
                    })
            })
    }

    fn index(&self, owner: &Locked) -> Result<usize, usize> {
        self.0
            .binary_search_by(|record| record.owner.id.cmp(&owner.id))
    }

    pub(super) fn read(&self, owner: &Locked) -> Result<Slots, Fault> {
        match self.index(owner) {
            Ok(i) if self.0[i].owner == *owner => Ok(self.0[i].slots),
            Ok(_) => Err(Fault::StateMismatch),
            Err(_) => Ok(Slots::default()),
        }
    }

    pub(super) fn publish(&mut self, owner: &Locked, slots: Slots) {
        match self.index(owner) {
            Ok(i) => self.0[i].slots = slots,
            Err(i) => self.0.insert(
                i,
                Record {
                    owner: owner.clone(),
                    slots,
                },
            ),
        }
    }
}
