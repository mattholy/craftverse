use crate::registry::StableId;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    Conflict,
    Exhausted,
    WriteFailed,
    ReadFailed,
}

/// Per-world immutable generations. Zero denotes no prior commit.
/// Publish the complete bytes only if the expected head still matches.
/// Failed commits must leave both reads and enumeration unchanged.
pub trait Store {
    fn revisions(&self, world: &StableId) -> Result<Vec<u64>, StoreError>;
    fn read(&self, world: &StableId, revision: u64) -> Result<Option<Vec<u8>>, StoreError>;
    fn commit(&mut self, world: &StableId, expected: u64, bytes: &[u8]) -> Result<u64, StoreError>;

    fn head(&self, world: &StableId) -> Result<u64, StoreError> {
        Ok(self.revisions(world)?.into_iter().max().unwrap_or(0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    AfterBytes(usize),
    BeforePublish,
}

#[derive(Default)]
pub struct MemoryStore {
    worlds: BTreeMap<StableId, BTreeMap<u64, Vec<u8>>>,
    fault: Option<Fault>,
}

impl MemoryStore {
    /// Arm a one-shot failure for the next non-conflicting write.
    pub fn fail_next(&mut self, fault: Fault) {
        self.fault = Some(fault);
    }
}

impl Store for MemoryStore {
    fn revisions(&self, world: &StableId) -> Result<Vec<u64>, StoreError> {
        Ok(self
            .worlds
            .get(world)
            .map(|v| v.keys().copied().collect())
            .unwrap_or_default())
    }

    fn read(&self, world: &StableId, revision: u64) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self
            .worlds
            .get(world)
            .and_then(|v| v.get(&revision))
            .cloned())
    }

    fn head(&self, world: &StableId) -> Result<u64, StoreError> {
        Ok(self
            .worlds
            .get(world)
            .and_then(|v| v.last_key_value())
            .map_or(0, |(&n, _)| n))
    }

    fn commit(&mut self, world: &StableId, expected: u64, bytes: &[u8]) -> Result<u64, StoreError> {
        if self.head(world)? != expected {
            return Err(StoreError::Conflict);
        }
        let next = expected.checked_add(1).ok_or(StoreError::Exhausted)?;
        let fault = self.fault.take();
        let count = match fault {
            Some(Fault::AfterBytes(n)) => n.min(bytes.len()),
            _ => bytes.len(),
        };
        let staged = bytes[..count].to_vec();
        if fault.is_some() {
            return Err(StoreError::WriteFailed);
        }
        self.worlds
            .entry(world.clone())
            .or_default()
            .insert(next, staged);
        Ok(next)
    }
}
