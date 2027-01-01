use super::{Archive, Document, Reference, State};
use crate::{
    entities::{Entities, EntityId},
    mod_host::PrivateState,
    registry::{Palette, Registry, StableId},
    save::{
        ChunkImage, DimensionInfo, Encoding, Error, Extension, Manifest, Sections, Store, checksum,
    },
    terrain::{
        Generator,
        dimensions::{Catalog, Dimension, Realm},
    },
    world::{ChunkPos, Phase},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Committed location is the referenced entity's body. No pending destination
/// is made visible until the host updates the entity and this record together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Travel {
    pub instance: StableId,
    pub entity: EntityId,
    pub return_instance: StableId,
    pub return_block: [i64; 3],
    pub epoch: u64,
}

pub struct InstanceState<'a> {
    pub tick: u64,
    pub entities: Entities,
    palette: Palette<'a>,
    // Last committed images survive unloading. Slots always match our live palette.
    saved: BTreeMap<ChunkPos, ChunkImage>,
}

impl InstanceState<'_> {
    /// Reuse committed edits when streaming a previously unloaded chunk back in.
    /// Pass slots in palette.names() order to ChunkImage::load.
    pub fn saved_chunk(&self, pos: ChunkPos) -> Option<&ChunkImage> {
        self.saved.get(&pos)
    }

    pub fn palette(&self) -> &Palette<'_> {
        &self.palette
    }
}

/// A single writer owns the realm and its complete commit boundary.
pub struct Session<'a> {
    world: StableId,
    revision: u64,
    catalog: &'a Catalog,
    template: StableId,
    generator: Generator,
    extensions: Vec<Extension>,
    realm: Realm<'a>,
    instances: BTreeMap<StableId, InstanceState<'a>>,
    pub travel: Vec<Travel>,
    pub references: Vec<Reference>,
    pub mods: PrivateState,
}

impl<'a> Session<'a> {
    pub fn new(
        world: StableId,
        catalog: &'a Catalog,
        template: StableId,
        generator: Generator,
        extensions: Vec<Extension>,
        mut palette: impl FnMut(&StableId) -> Palette<'a>,
    ) -> Result<Self, Error> {
        let realm = Realm::new(world.clone(), catalog, template.as_str(), generator)
            .map_err(|_| Error::Invalid)?;
        let recipe = catalog.template(template.as_str()).ok_or(Error::Invalid)?;
        let instances = recipe
            .instances
            .iter()
            .map(|spec| {
                (
                    spec.id.clone(),
                    InstanceState {
                        tick: 0,
                        entities: Entities::default(),
                        palette: palette(&spec.id),
                        saved: BTreeMap::new(),
                    },
                )
            })
            .collect();
        Ok(Self {
            world,
            revision: 0,
            catalog,
            template,
            generator,
            extensions,
            realm,
            instances,
            travel: vec![],
            references: vec![],
            mods: PrivateState::default(),
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn get(&self, name: &str) -> Option<(&Dimension<'a>, &InstanceState<'a>)> {
        Some((self.realm.get(name)?, self.instances.get(name)?))
    }

    pub fn get_mut(&mut self, name: &str) -> Option<(&mut Dimension<'a>, &mut InstanceState<'a>)> {
        Some((self.realm.get_mut(name)?, self.instances.get_mut(name)?))
    }

    fn validate_travel(&self) -> Result<(), Error> {
        let valid = |id: &StableId, block: [i64; 3]| {
            self.get(id.as_str()).is_some_and(|(dim, _)| {
                let [min, end] = dim.definition().bounds;
                (min..end).contains(&block[1])
            })
        };
        let mut maps = BTreeSet::new();
        let mut portals = BTreeSet::new();
        for reference in &self.references {
            let dest = match reference {
                Reference::Portal {
                    instance,
                    block,
                    to,
                } => {
                    if !valid(instance, *block) || !portals.insert((instance, block)) {
                        return Err(Error::Invalid);
                    }
                    to
                }
                Reference::Map { id, center } => {
                    if id.kind() != "item" || !maps.insert(id) {
                        return Err(Error::Invalid);
                    }
                    center
                }
            };
            if dest.world != self.world || !valid(&dest.instance, dest.block) {
                return Err(Error::Invalid);
            }
        }
        let mut actors = BTreeSet::new();
        for t in &self.travel {
            let (_, state) = self.get(t.instance.as_str()).ok_or(Error::Invalid)?;
            let (dest, _) = self.get(t.return_instance.as_str()).ok_or(Error::Invalid)?;
            let [min, end] = dest.definition().bounds;
            if state.entities.get(t.entity).is_none()
                || !(min..end).contains(&t.return_block[1])
                || !actors.insert((&t.instance, t.entity))
            {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }

    /// Call between ticks. Return Some(generated base) for deltas, None for full
    /// images. The store publishes every dimension and transfer in one operation.
    pub fn commit(
        &mut self,
        store: &mut impl Store,
        mut base: impl FnMut(&Dimension<'_>, &Palette<'_>, ChunkPos) -> Result<Option<Sections>, Error>,
    ) -> Result<u64, Error> {
        self.validate_travel()?;
        let next = self.revision.checked_add(1).ok_or(Error::Invalid)?;
        let mut dimensions = vec![];
        let mut states = vec![];
        for (id, state) in &self.instances {
            let dim = self.realm.get(id.as_str()).ok_or(Error::Invalid)?;
            let world = dim.world();
            let mut chunks = state.saved.clone();
            for (pos, revision) in world.modified() {
                if let Some(old) = chunks.get(&pos) {
                    if revision == old.revision() && world.phase(pos) == Phase::Ready {
                        continue;
                    }
                    if revision <= old.revision() {
                        return Err(Error::Invalid);
                    }
                }
                let image = match base(dim, &state.palette, pos)? {
                    Some(data) => {
                        if data.values().any(|section| {
                            section
                                .cells()
                                .any(|(_, v)| state.palette.slot(v.id).is_none())
                        }) {
                            return Err(Error::Invalid);
                        }
                        ChunkImage::capture(world, pos, Encoding::Delta, &data)?
                    }
                    None => ChunkImage::capture(world, pos, Encoding::Full, &Sections::new())?,
                };
                chunks.insert(pos, image);
            }
            dimensions.push(DimensionInfo {
                instance: id.clone(),
                tick: state.tick,
                palette: state.palette.names().to_vec(),
            });
            states.push(State {
                instance: id.clone(),
                entities: state.entities.snapshot(),
                chunks: chunks.into_values().collect(),
            });
        }
        let manifest = Manifest::new(
            self.world.clone(),
            next,
            self.template.clone(),
            self.generator,
            self.extensions.clone(),
            dimensions,
        )?;
        let archive = Archive(Document {
            manifest,
            catalog: checksum(self.catalog.manifest().as_bytes()),
            states,
            travel: self.travel.clone(),
            references: self.references.clone(),
            mods: self.mods.clone(),
        });
        archive.check(self.catalog, &self.extensions)?;
        store
            .commit(&self.world, self.revision, &archive.encode()?)
            .map_err(Error::Store)?;
        // The exclusive borrow pins all captured revisions until publication.
        for state in archive.0.states {
            let (dim, live) = self
                .get_mut(state.instance.as_str())
                .expect("validated instance");
            live.saved = state
                .chunks
                .into_iter()
                .map(|image| (image.pos(), image))
                .collect();
            for &pos in live.saved.keys() {
                if dim.world().phase(pos) == Phase::Dirty {
                    dim.storage()
                        .begin_save(pos)
                        .expect("pinned dirty chunk")
                        .confirm();
                }
            }
        }
        self.revision = next;
        Ok(next)
    }
}

impl Archive {
    pub fn latest(
        store: &impl Store,
        world: &StableId,
        catalog: &Catalog,
        installed: &[Extension],
    ) -> Result<Option<Self>, Error> {
        let revision = store.head(world).map_err(Error::Store)?;
        if revision == 0 {
            return Ok(None);
        }
        let bytes = store
            .read(world, revision)
            .map_err(Error::Store)?
            .ok_or(Error::Corrupt)?;
        let archive = Self::read(&bytes, catalog, installed)?;
        if archive.manifest().world != *world || archive.manifest().revision != revision {
            return Err(Error::Corrupt);
        }
        Ok(Some(archive))
    }

    /// Build a private realm first. Any failed dependency, chunk or link drops
    /// all staged dimensions together, leaving the caller's current realm intact.
    pub fn restore<'a>(
        self,
        catalog: &'a Catalog,
        registry: &'a Registry,
        mut regenerate: impl FnMut(&Dimension<'_>, &Palette<'_>, ChunkPos) -> Result<Sections, Error>,
    ) -> Result<Session<'a>, Error> {
        self.check(catalog, &self.0.manifest.extensions)?;
        let Document {
            manifest,
            states,
            travel,
            references,
            mods,
            ..
        } = self.0;
        let generator = manifest.generator()?;
        let mut realm = Realm::new(
            manifest.world.clone(),
            catalog,
            manifest.template.as_str(),
            generator,
        )
        .map_err(|_| Error::Invalid)?;
        let mut instances = BTreeMap::new();
        for (info, state) in manifest.dimensions.into_iter().zip(states) {
            let dim = realm
                .get_mut(info.instance.as_str())
                .ok_or(Error::Invalid)?;
            let (palette, slots) = registry
                .palette(&info.palette)
                .map_err(|_| Error::Invalid)?;
            let entities = Entities::from_snapshot(state.entities).map_err(|_| Error::Invalid)?;
            let mut saved = BTreeMap::new();
            for image in state.chunks {
                let pos = image.pos();
                let base = match image.encoding() {
                    Encoding::Full => Sections::new(),
                    Encoding::Delta => regenerate(dim, &palette, pos)?,
                };
                let world = dim.storage();
                let generation = world.request(pos).map_err(|_| Error::Invalid)?;
                world
                    .begin_generation(&generation)
                    .map_err(|_| Error::Invalid)?;
                image.load(world, &generation, &slots, &base)?;
                let normalized = if palette.names() == info.palette {
                    image
                } else {
                    ChunkImage::capture(world, pos, image.encoding(), &base)?
                };
                saved.insert(pos, normalized);
            }
            instances.insert(
                info.instance,
                InstanceState {
                    tick: info.tick,
                    entities,
                    palette,
                    saved,
                },
            );
        }
        let session = Session {
            world: manifest.world,
            revision: manifest.revision,
            catalog,
            template: manifest.template,
            generator,
            extensions: manifest.extensions,
            realm,
            instances,
            travel,
            references,
            mods,
        };
        session.validate_travel()?;
        Ok(session)
    }
}
