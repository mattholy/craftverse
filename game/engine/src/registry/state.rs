use super::{RegistrationError, Registry, Source};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Facing {
    North,
    East,
    South,
    West,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8")]
pub struct Brightness(u8);

impl TryFrom<u8> for Brightness {
    type Error = &'static str;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if value > 15 {
            return Err("brightness outside 0..=15");
        }
        Ok(Self(value))
    }
}

impl Brightness {
    pub fn level(self) -> u8 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockState {
    pub facing: Facing,
    pub brightness: Brightness,
}

impl Registry {
    /// Host-provided combinations are separate from SDK draft 1 definitions.
    pub fn register_states(
        &mut self,
        id: &str,
        source: Source<'_>,
    ) -> Result<(), RegistrationError> {
        let error = |message: &str| RegistrationError::new(source.path, format!("{id}: {message}"));
        let block = self.block(id).ok_or_else(|| error("unknown block"))?;
        if block.definition.is_some() || self.states.contains_key(id) {
            return Err(error("states already registered"));
        }
        let entries: Vec<BlockState> = source.parse()?;
        if entries.is_empty() {
            return Err(error("empty state list"));
        }
        let mut states = BTreeSet::new();
        for state in entries {
            if !states.insert(state) {
                return Err(error("duplicate block state"));
            }
        }
        self.states.insert(block.id.clone(), states);
        Ok(())
    }

    pub fn states(&self, id: &str) -> Option<&BTreeSet<BlockState>> {
        self.states.get(id)
    }

    pub fn load_state(
        &self,
        id: &str,
        source: Source<'_>,
    ) -> Result<BlockState, RegistrationError> {
        let state = source.parse()?;
        if !self
            .states(id)
            .is_some_and(|states| states.contains(&state))
        {
            return Err(RegistrationError::new(
                source.path,
                format!("unregistered state for {id}"),
            ));
        }
        Ok(state)
    }
}
