//! Portable world snapshots. File access and package resolution belong to the host.
use crate::{
    registry::StableId,
    terrain::{Generator, RestoreError},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const FORMAT: u32 = 2;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Corrupt,
    Store(StoreError),
    Truncated,
    UnknownFormat(u32),
    Generator(RestoreError),
    MissingDependency(String),
    DependencyMismatch(String),
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(bytes).map_err(|e| {
        if e.is_eof() {
            Error::Truncated
        } else {
            Error::Invalid
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    pub namespace: String,
    pub version: String,
    /// Opaque content digest supplied by the package resolver.
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DimensionInfo {
    pub instance: StableId,
    pub tick: u64,
    /// Ordered by saved slot, never by the loading registry's runtime ID.
    pub palette: Vec<StableId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    format: u32,
    pub world: StableId,
    pub revision: u64,
    pub template: StableId,
    generator: serde_json::Value,
    pub extensions: Vec<Extension>,
    pub dimensions: Vec<DimensionInfo>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyManifest {
    format: u32,
    world: String,
    revision: u64,
    generator: serde_json::Value,
    extensions: Vec<Extension>,
    tick: u64,
    palette: Vec<String>,
}

/// The host selects the original template and its primary instance for v1.
pub struct LegacyHome {
    pub template: StableId,
    pub instance: StableId,
}

impl LegacyManifest {
    fn upgrade(self, home: LegacyHome) -> Result<Manifest, Error> {
        if self.format != 1 {
            return Err(Error::UnknownFormat(self.format));
        }
        // Only the version-one manifest used untyped names. Its fields supply
        // the missing kind without guessing from the currently loaded packs.
        let legacy = |s: &str, kind| {
            let (owner, name) = s.split_once(':').ok_or(Error::Invalid)?;
            StableId::new(owner, kind, name).map_err(|_| Error::Invalid)
        };
        Ok(Manifest {
            format: FORMAT,
            world: legacy(&self.world, "save")?,
            revision: self.revision,
            template: home.template,
            generator: self.generator,
            extensions: self.extensions,
            dimensions: vec![DimensionInfo {
                instance: home.instance,
                tick: self.tick,
                palette: self
                    .palette
                    .iter()
                    .map(|v| legacy(v, "block"))
                    .collect::<Result<_, _>>()?,
            }],
        })
    }
}

impl Manifest {
    pub fn new(
        world: StableId,
        revision: u64,
        template: StableId,
        generator: Generator,
        extensions: Vec<Extension>,
        dimensions: Vec<DimensionInfo>,
    ) -> Result<Self, Error> {
        let manifest = Self {
            format: FORMAT,
            world,
            revision,
            template,
            generator: parse(generator.manifest().map_err(|_| Error::Invalid)?.as_bytes())?,
            extensions,
            dimensions,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn generator(&self) -> Result<Generator, Error> {
        Generator::restore(&self.generator.to_string()).map_err(Error::Generator)
    }

    fn validate(&self) -> Result<(), Error> {
        if self.format != FORMAT {
            return Err(Error::UnknownFormat(self.format));
        }
        self.generator()?;
        let mut ids = BTreeSet::new();
        if self.revision == 0
            || self.world.kind() != "save"
            || self.template.kind() != "template"
            || self.dimensions.is_empty()
            || self.dimensions.iter().any(|d| {
                d.instance.kind() != "world"
                    || !ids.insert(&d.instance)
                    || d.palette.iter().any(|id| id.kind() != "block")
                    || d.palette.iter().collect::<BTreeSet<_>>().len() != d.palette.len()
            })
        {
            return Err(Error::Invalid);
        }
        let mut packages = BTreeSet::new();
        for ext in &self.extensions {
            if !packages.insert(&ext.namespace)
                || ext.version.trim().is_empty()
                || ext.digest.trim().is_empty()
                || !crate::registry::valid_name(&ext.namespace)
            {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        serde_json::to_vec(self).map_err(|_| Error::Invalid)
    }

    pub fn read(bytes: &[u8], home: LegacyHome) -> Result<Self, Error> {
        #[derive(Deserialize)]
        struct Header {
            format: u32,
        }
        let manifest = match parse::<Header>(bytes)?.format {
            1 => parse::<LegacyManifest>(bytes)?.upgrade(home)?,
            FORMAT => parse::<Self>(bytes)?,
            other => return Err(Error::UnknownFormat(other)),
        };
        manifest.validate()?;
        Ok(manifest)
    }
}

mod chunk;
pub use chunk::{ChunkImage, Encoding, Sections};

// FNV-1a for accidental corruption and mismatched terrain, not authentication.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

mod store;
pub use store::{Fault, MemoryStore, Store, StoreError};

mod archive;
pub use archive::{Archive, Destination, InstanceState, Reference, Session, Travel};
