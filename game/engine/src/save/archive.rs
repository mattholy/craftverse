use super::{
    ChunkImage, DimensionInfo, Error, Extension, FORMAT, LegacyHome, LegacyManifest, Manifest,
    checksum, parse,
};
use crate::{
    entities::{Entities, Snapshot},
    mod_host::PrivateState,
    registry::StableId,
    terrain::dimensions::Catalog,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAGIC: &[u8; 4] = b"CVS\0";
const HEADER: usize = 4 + 4 + 8 + 8;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Legacy {
    manifest: LegacyManifest,
    entities: Snapshot,
    chunks: Vec<ChunkImage>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    instance: StableId,
    entities: Snapshot,
    chunks: Vec<ChunkImage>,
}

/// Instance IDs are local to the template. The world component must follow a
/// copied snapshot even when the destination instance has the same stable ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
    pub world: StableId,
    pub instance: StableId,
    pub block: [i64; 3],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Reference {
    Portal {
        instance: StableId,
        block: [i64; 3],
        to: Destination,
    },
    Map {
        id: StableId,
        center: Destination,
    },
}
impl Reference {
    fn target(&mut self) -> &mut Destination {
        match self {
            Self::Portal { to, .. } => to,
            Self::Map { center, .. } => center,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    manifest: Manifest,
    catalog: u64,
    states: Vec<State>,
    #[serde(default)]
    travel: Vec<Travel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    references: Vec<Reference>,
    #[serde(default, skip_serializing_if = "PrivateState::is_empty")]
    mods: PrivateState,
}

/// Checked world document. Semantic validation of generated terrain happens on load.
#[derive(Serialize)]
#[serde(transparent)]
pub struct Archive(Document);
impl Archive {
    pub fn manifest(&self) -> &Manifest {
        &self.0.manifest
    }

    fn check(&self, catalog: &Catalog, installed: &[Extension]) -> Result<(), Error> {
        self.0.manifest.validate()?;
        if !self.0.mods.valid(&self.0.manifest.extensions) {
            return Err(Error::Invalid);
        }
        for required in &self.0.manifest.extensions {
            let ns = &required.namespace;
            let mut candidates = installed.iter().filter(|e| e.namespace == *ns);
            let found = candidates
                .next()
                .ok_or_else(|| Error::MissingDependency(ns.clone()))?;
            if found != required || candidates.next().is_some() {
                return Err(Error::DependencyMismatch(ns.clone()));
            }
        }
        let name = self.0.manifest.template.as_str();
        let template = catalog
            .template(name)
            .ok_or_else(|| Error::MissingDependency(name.into()))?;
        if self.0.catalog != checksum(catalog.manifest().as_bytes()) {
            return Err(Error::DependencyMismatch(name.into()));
        }
        if self.0.states.len() != self.0.manifest.dimensions.len()
            || self.0.states.len() != template.instances.len()
        {
            return Err(Error::Invalid);
        }
        for ((info, state), spec) in self
            .0
            .manifest
            .dimensions
            .iter()
            .zip(&self.0.states)
            .zip(&template.instances)
        {
            let mut chunks = BTreeSet::new();
            if state.instance != info.instance
                || state.instance != spec.id
                || state
                    .chunks
                    .iter()
                    .any(|c| !chunks.insert(c.pos()) || !c.valid_slots(info.palette.len()))
            {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }

    /// Upgrade into a separate generation. The original bytes are never mutated.
    pub fn migrate(
        bytes: &[u8],
        catalog: &Catalog,
        template: StableId,
        installed: &[Extension],
    ) -> Result<Self, Error> {
        let Legacy {
            manifest,
            entities,
            chunks,
        } = parse(bytes)?;
        let recipe = catalog
            .template(template.as_str())
            .ok_or_else(|| Error::MissingDependency(template.as_str().into()))?;
        let mut manifest = manifest.upgrade(LegacyHome {
            template,
            instance: recipe.start.clone(),
        })?;
        manifest.validate()?;
        manifest.revision = manifest.revision.checked_add(1).ok_or(Error::Invalid)?;
        let primary = manifest.dimensions.pop().ok_or(Error::Invalid)?;
        let mut original = Some(State {
            instance: recipe.start.clone(),
            entities: Entities::from_snapshot(entities)
                .map_err(|_| Error::Invalid)?
                .snapshot(),
            chunks,
        });
        let mut states = Vec::new();
        for spec in &recipe.instances {
            if spec.id == recipe.start {
                // A nonzero salt would silently change the original terrain seed.
                if spec.salt != 0 {
                    return Err(Error::Invalid);
                }
                manifest.dimensions.push(primary.clone());
                states.push(original.take().ok_or(Error::Invalid)?);
            } else {
                manifest.dimensions.push(DimensionInfo {
                    instance: spec.id.clone(),
                    tick: 0,
                    palette: primary.palette.clone(),
                });
                states.push(State {
                    instance: spec.id.clone(),
                    entities: Entities::default().snapshot(),
                    chunks: vec![],
                });
            }
        }
        let archive = Self(Document {
            manifest,
            catalog: checksum(catalog.manifest().as_bytes()),
            states,
            travel: vec![],
            references: vec![],
            mods: PrivateState::default(),
        });
        archive.check(catalog, installed)?;
        Ok(archive)
    }

    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut bytes = vec![0; HEADER];
        serde_json::to_writer(&mut bytes, self).map_err(|_| Error::Invalid)?;
        let body = &bytes[HEADER..];
        let size = body.len() as u64;
        let sum = checksum(body);
        bytes[..4].copy_from_slice(MAGIC);
        bytes[4..8].copy_from_slice(&FORMAT.to_le_bytes());
        bytes[8..16].copy_from_slice(&size.to_le_bytes());
        bytes[16..HEADER].copy_from_slice(&sum.to_le_bytes());
        Ok(bytes)
    }

    pub fn read(bytes: &[u8], catalog: &Catalog, installed: &[Extension]) -> Result<Self, Error> {
        let archive = Self::decode(bytes)?;
        archive.check(catalog, installed)?;
        Ok(archive)
    }

    /// Validate pinned metadata for transport without claiming dependencies
    /// are installed. Normal loading still requires an exact installed set.
    pub fn portable(
        bytes: &[u8],
        catalog: &Catalog,
        source: &StableId,
        target: StableId,
    ) -> Result<Vec<u8>, Error> {
        let mut archive = Self::decode(bytes)?;
        if archive.manifest().world != *source {
            return Err(Error::Invalid);
        }
        archive.check(catalog, &archive.manifest().extensions)?;
        if source != &target {
            for link in &mut archive.0.references {
                let dest = link.target();
                if dest.world != *source {
                    return Err(Error::Invalid);
                }
                dest.world = target.clone();
            }
            archive.0.manifest.world = target;
            archive.0.mods = PrivateState::default();
        }
        let out = if source == &archive.manifest().world {
            bytes.to_vec()
        } else {
            archive.encode()?
        };
        archive.restore(catalog, &crate::registry::Registry::default(), |_, _, _| {
            Err(Error::Invalid)
        })?;
        Ok(out)
    }

    fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let body = bytes.get(HEADER..).ok_or(Error::Truncated)?;
        if &bytes[..4] != MAGIC {
            return Err(Error::Corrupt);
        }
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        if version != FORMAT {
            return Err(Error::UnknownFormat(version));
        }
        let size = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        if size > body.len() as u64 {
            return Err(Error::Truncated);
        }
        if size != body.len() as u64 || checksum(body).to_le_bytes() != bytes[16..HEADER] {
            return Err(Error::Corrupt);
        }
        Ok(Self(parse(body)?))
    }
}

mod session;
pub use session::{InstanceState, Session, Travel};
