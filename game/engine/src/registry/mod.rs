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

pub(crate) fn valid_package_id(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

impl TryFrom<String> for StableId {
    type Error = String;

    fn try_from(value: String) -> Result<Self, String> {
        let mut parts = value.split(':');
        let package = parts.next().unwrap_or_default();
        let kind = parts.next().unwrap_or_default();
        let name = parts.next().unwrap_or_default();
        if valid_package_id(package)
            && Self::KINDS.contains(&kind)
            && (if kind == "permission" {
                valid_package_id(name)
            } else {
                valid_name(name)
            })
            && parts.next().is_none()
        {
            Ok(Self(value))
        } else {
            Err(format!("invalid stable ID {value:?}"))
        }
    }
}

impl StableId {
    /// Content namespaces shared by package data, the live host and saves.
    /// A reserved kind does not grant a package an implementation or capability.
    pub const KINDS: &[&str] = &[
        "world",
        "item",
        "block",
        "entity",
        "structure",
        "structure_segment",
        "particle",
        "dimension",
        "template",
        "biome",
        "vegetation",
        "resource",
        "save",
        "tag",
        "recipe",
        "station",
        "process",
        "start",
        "tool_kind",
        "fence_group",
        "loot_table",
        "attribute",
        "effect",
        "setting",
        "ui",
        "panel",
        "action",
        "sound",
        "hint",
        "permission",
    ];

    pub fn new(package: &str, kind: &str, name: &str) -> Result<Self, String> {
        Self::try_from(format!("{package}:{kind}:{name}"))
    }

    pub fn package(&self) -> &str {
        self.0.split_once(':').unwrap().0
    }

    pub fn kind(&self) -> &str {
        self.0.split(':').nth(1).unwrap()
    }

    pub fn name(&self) -> &str {
        self.0.rsplit_once(':').unwrap().1
    }

    pub fn require(self, expected: &str) -> Result<Self, String> {
        if self.kind() == expected {
            Ok(self)
        } else {
            Err(format!("expected {expected} ID, got {}", self.as_str()))
        }
    }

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
            let basename = file.path.rsplit(['/', '\\']).next().unwrap();
            if block.id.package() != pack.id
                || block.id.kind() != "block"
                || basename.strip_suffix(".json") != Some(block.id.name())
            {
                return Err(error(&format!(
                    "{} does not match package {} and file name",
                    block.id.as_str(),
                    pack.id
                )));
            }
            if let Some(group) = block
                .definition
                .as_ref()
                .and_then(|d| d.fence_group.as_ref())
                && group.package() != pack.id
                && (!pack.dependencies.contains_key(group.package())
                    || !self.blocks.values().any(|(b, _)| {
                        b.id.package() == group.package()
                            && b.definition.as_ref().and_then(|d| d.fence_group.as_ref())
                                == Some(group)
                    }))
            {
                return Err(error("unknown or undeclared fence group"));
            }
            pending.insert(block.id.clone(), (block, file.path.to_owned()));
        }
        // Resolve only after all files are parsed, regardless of source order.
        let mut walls = std::collections::BTreeSet::new();
        for (block, path) in pending.values() {
            let Some(wall) = block
                .definition
                .as_ref()
                .and_then(|d| d.wall_variant.as_ref())
            else {
                continue;
            };
            if !walls.insert(wall)
                || !pending
                    .get(wall)
                    .and_then(|(b, _)| b.definition.as_ref())
                    .is_some_and(|d| {
                        d.model == Model::Elements
                            && d.collision == crate::physics::Shape::Empty
                            && d.initial.len() == 1
                            && d.initial.contains_key("facing")
                    })
            {
                return Err(RegistrationError::new(
                    path,
                    "invalid or shared wall variant",
                ));
            }
        }
        self.blocks.append(&mut pending);
        self.packs
            .insert(pack.id.clone(), (pack, origin.to_owned()));
        Ok(())
    }
}

mod definition;
pub(crate) use definition::properties;
pub use definition::{
    BlockDefinition, MaterialQueue, Medium, Model, Properties, ResolvedBlock, StateRef,
};

mod palette;
pub use palette::{Palette, PaletteError, RuntimeId, Slot};

mod state;
pub use state::{BlockState, Brightness, Facing};

mod tags;
pub use tags::ResolvedTags;
