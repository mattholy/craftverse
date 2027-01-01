use super::{BiomeRule, Catalog, DimensionType, Instance};
use crate::{
    WorldBounds,
    registry::StableId,
    terrain::{Generator, RestoreError},
    world::World,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Scope {
    pub world: StableId,
    pub instance: StableId,
}

/// The lifetime pins a single frozen catalog even if the host installs new packs.
pub struct Realm<'a> {
    instances: BTreeMap<StableId, Dimension<'a>>,
    start: StableId,
    spawn: Option<crate::coords::Block>,
}

pub struct Dimension<'a> {
    pub(super) catalog: &'a Catalog,
    pub(super) rules: Vec<&'a BiomeRule>,
    pub(super) kind: &'a DimensionType,
    scope: Scope,
    storage: World,
    pub(super) generator: Generator,
}

impl DimensionType {
    /// Applies this recipe to an already salted seed.
    pub fn configure(&self, generator: Generator) -> Option<Generator> {
        generator
            .with_wild(self.wild)
            .with_foothills(self.foothills)
            .and_then(|g| g.with_highlands(self.highlands))
    }
}

impl<'a> Realm<'a> {
    pub fn new(
        world: StableId,
        catalog: &'a Catalog,
        template: &str,
        base: Generator,
    ) -> Result<Self, String> {
        let world = world.require("save")?;
        let recipe = catalog.template(template).ok_or("unknown template")?;
        let mut realm = Self {
            instances: BTreeMap::new(),
            start: recipe.start.clone(),
            spawn: recipe.spawn.map(crate::coords::Block),
        };
        for spec in &recipe.instances {
            realm.insert(world.clone(), catalog, spec, base)?;
        }
        Ok(realm)
    }

    pub fn start(&self) -> (&Dimension<'a>, Option<crate::coords::Block>) {
        (&self.instances[&self.start], self.spawn)
    }

    fn insert(
        &mut self,
        world: StableId,
        catalog: &'a Catalog,
        spec: &Instance,
        mut generator: Generator,
    ) -> Result<(), String> {
        let kind = catalog
            .dimension(spec.dimension.as_str())
            .ok_or("missing type")?;
        let [min, end] = kind.bounds;
        let bounds = WorldBounds::new(min, end).ok_or("invalid bounds")?;
        generator.seed ^= spec.salt;
        let generator = kind.configure(generator).ok_or("invalid dimension")?;
        let scope = Scope {
            world,
            instance: spec.id.clone(),
        };
        let storage = World::new(bounds);
        // Resolve stable IDs once, outside the voxel sampling loop.
        let rules = kind.biomes.iter().map(|id| &catalog.biomes[id]).collect();
        self.instances.insert(
            spec.id.clone(),
            Dimension {
                catalog,
                kind,
                rules,
                scope,
                storage,
                generator,
            },
        );
        Ok(())
    }
    pub fn get(&self, id: &str) -> Option<&Dimension<'a>> {
        self.instances.get(id)
    }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Dimension<'a>> {
        self.instances.get_mut(id)
    }
}

impl Dimension<'_> {
    pub fn scope(&self) -> &Scope {
        &self.scope
    }
    pub fn definition(&self) -> &DimensionType {
        self.kind
    }
    pub fn world(&self) -> &World {
        &self.storage
    }
    pub fn storage(&mut self) -> &mut World {
        &mut self.storage
    }
    pub fn recipe(&self) -> String {
        let generator: serde_json::Value =
            serde_json::from_str(&self.generator.manifest().unwrap()).unwrap();
        serde_json::json!({
            "world": self.scope.world,
            "instance": self.scope.instance,
            "type": self.kind.id,
            "catalog": self.catalog,
            "generator": generator,
        })
        .to_string()
    }
    /// Validate the saved generator before accepting any chunk snapshot.
    pub fn verify(&self, json: &str) -> Result<(), RestoreError> {
        let saved: serde_json::Value =
            serde_json::from_str(json).map_err(|_| RestoreError::InvalidSettings)?;
        Generator::restore(&saved["generator"].to_string())?;
        if saved != serde_json::from_str::<serde_json::Value>(&self.recipe()).unwrap() {
            return Err(RestoreError::InvalidSettings);
        }
        Ok(())
    }
}

impl Catalog {
    /// Resolve a single, already salted view once per generation job.
    pub fn sampler<'a>(&'a self, spec: &Instance, generator: Generator) -> Option<Dimension<'a>> {
        let kind = self.dimension(spec.dimension.as_str())?;
        let [min, end] = kind.bounds;
        let generator = kind.configure(generator)?;
        Some(Dimension {
            catalog: self,
            kind,
            generator,
            rules: kind.biomes.iter().map(|id| &self.biomes[id]).collect(),
            scope: Scope {
                world: "local:save:session".to_owned().try_into().ok()?,
                instance: spec.id.clone(),
            },
            storage: World::new(WorldBounds::new(min, end)?),
        })
    }
}
