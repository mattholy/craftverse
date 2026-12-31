//! Content registration from host-provided files, without filesystem assumptions.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct StableId(String);

pub(crate) fn valid_name(value: &str) -> bool {
    value.starts_with(|c: char| c.is_ascii_lowercase())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl TryFrom<String> for StableId {
    type Error = String;

    fn try_from(value: String) -> Result<Self, String> {
        if value
            .split_once(':')
            .is_some_and(|(ns, name)| valid_name(ns) && valid_name(name))
        {
            Ok(Self(value))
        } else {
            Err(format!("invalid stable ID {value:?}"))
        }
    }
}

impl StableId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::borrow::Borrow<str> for StableId {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct RegistrationError {
    pub path: String,
    pub message: String,
}

impl RegistrationError {
    pub(crate) fn new(path: &str, message: impl ToString) -> Self {
        Self {
            path: path.into(),
            message: message.to_string(),
        }
    }
}

impl fmt::Display for RegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}
impl std::error::Error for RegistrationError {}

#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub path: &'a str,
    pub json: &'a str,
}

impl Source<'_> {
    pub(crate) fn parse<T: serde::de::DeserializeOwned>(self) -> Result<T, RegistrationError> {
        serde_json::from_str(self.json).map_err(|e| RegistrationError::new(self.path, e))
    }
}

pub use crate::packs::Manifest;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub id: StableId,
    pub name: String,
    /// Identity-only draft blocks are valid catalog entries, not placement definitions.
    #[serde(default, deserialize_with = "definition::definition")]
    pub definition: Option<BlockDefinition>,
}

#[derive(Debug, Default)]
pub struct Registry {
    packs: BTreeMap<String, (Manifest, String)>,
    blocks: BTreeMap<StableId, (Block, String)>,
    states: BTreeMap<StableId, std::collections::BTreeSet<BlockState>>,
}

impl Registry {
    pub fn manifest(&self, namespace: &str) -> Option<&Manifest> {
        self.packs.get(namespace).map(|(pack, _)| pack)
    }

    pub fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.get(id).map(|(block, _)| block)
    }

    /// Validate the complete pack before publishing any entries.
    pub fn register(
        &mut self,
        source: Source<'_>,
        files: &[Source<'_>],
    ) -> Result<(), RegistrationError> {
        let pack = Manifest::parse(source)?;
        if files.is_empty() {
            return Err(RegistrationError::new(source.path, "no block definitions"));
        }
        self.register_mod(pack, source.path, files)
    }

    pub(crate) fn register_mod(
        &mut self,
        pack: Manifest,
        origin: &str,
        files: &[Source<'_>],
    ) -> Result<(), RegistrationError> {
        let error = |reason: &str| RegistrationError::new(origin, reason);
        if !matches!(pack.kind, crate::packs::Kind::Mod { .. }) {
            return Err(error("expected a mod"));
        }
        if let Some((_, first)) = self.packs.get(&pack.id) {
            return Err(error(&format!(
                "duplicate package {} first declared at {first}",
                pack.id
            )));
        }
        let mut pending = BTreeMap::new();
        for file in files {
            let definition::Object(block) = file.parse::<definition::Object<Block>>()?;
            let error = |reason: &str| RegistrationError::new(file.path, reason);
            if block.name.is_empty() {
                return Err(error("empty block name"));
            }
            if let Some((_, first)) = pending.get(&block.id) {
                return Err(error(&format!(
                    "duplicate block {} first declared at {first}",
                    block.id.as_str()
                )));
            }
            let (namespace, local) = block.id.as_str().split_once(':').unwrap();
            let basename = file.path.rsplit(['/', '\\']).next().unwrap();
            if namespace != pack.id || basename.strip_suffix(".json") != Some(local) {
                return Err(error(&format!(
                    "{} does not match package {} and file name",
                    block.id.as_str(),
                    pack.id
                )));
            }
            pending.insert(block.id.clone(), (block, file.path.to_owned()));
        }
        self.blocks.append(&mut pending);
        self.packs
            .insert(pack.id.clone(), (pack, origin.to_owned()));
        Ok(())
    }
}

mod definition;
pub use definition::{BlockDefinition, MaterialQueue, Model, Properties, ResolvedBlock, StateRef};

mod palette;
pub use palette::{Palette, RuntimeId, Slot};

mod state;
pub use state::{BlockState, Brightness, Facing};

mod tags;
pub use tags::ResolvedTags;
