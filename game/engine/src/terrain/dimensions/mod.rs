//! Immutable, host-provided world recipes. Only generator algorithms and
//! measurable habitat inputs are built in. World types and biomes are data.
use crate::{registry::StableId, terrain::Material};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub enum Algorithm {
    Terrain,
    Cavern,
    Islands,
    Empty,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub enum Habitat {
    Any,
    Land,
    Mesa,
    Alpine,
    Snow,
    Island,
    Beach,
    SporeShore,
    Cliff,
    River,
    Lake,
    Wetland,
    Ocean,
    Seafloor,
    Cave,
    Cavern,
    Sky,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BiomeRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cavern: Option<CavernBiome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paint: Option<Paint>,
    pub id: StableId,
    #[serde(default)]
    pub targets: BTreeSet<StableId>,
    pub habitat: Habitat,
    pub weight: u16,
    #[serde(default)]
    pub priority: u8,
    pub temperature: Option<[i32; 2]>,
    pub moisture: Option<[i32; 2]>,
    pub elevation: Option<[i32; 2]>,
    pub depth: Option<[i32; 2]>,
    pub variation: Option<[i32; 2]>,
    pub surface: Option<Material>,
    pub vegetation: Option<StableId>,
    pub resource: Option<StableId>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DimensionType {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlands: Option<super::Highlands>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deep: Option<(i64, StableId)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub veins: Vec<Vein>,
    pub id: StableId,
    pub algorithm: Algorithm,
    pub bounds: [i64; 2],
    pub lava_level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vaults: Option<Vaults>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archipelago: Option<Archipelago>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<(Material, StableId)>,
    #[serde(default)]
    pub precipitation: bool,
    #[serde(default, skip_serializing_if = "super::version::is_zero")]
    pub foothills: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wild: bool,
    #[serde(default)]
    pub biomes: BTreeSet<StableId>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub id: StableId,
    pub dimension: StableId,
    pub salt: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub id: StableId,
    pub start: StableId,
    /// Optional feet position in the starting instance. Omit for host-selected spawns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn: Option<[i64; 3]>,
    #[serde(default)]
    pub instances: Vec<Instance>,
    /// Expanded into instances when freezing, after all providers are known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    imports: Vec<StableId>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    #[serde(default)]
    worlds: Vec<Instance>,
    #[serde(default)]
    structures: Vec<Structure>,
    version: u32,
    #[serde(default)]
    requires: BTreeSet<String>,
    #[serde(default)]
    biomes: Vec<BiomeRule>,
    #[serde(default)]
    dimensions: Vec<DimensionType>,
    #[serde(default)]
    templates: Vec<Template>,
}

#[derive(Debug, Serialize, Default)]
pub struct Catalog {
    // Include the geometry revision even for packs using implicit defaults.
    #[serde(skip_serializing_if = "super::version::is_zero")]
    relief_version: u8,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    structures: BTreeMap<StableId, Structure>,
    versions: BTreeMap<String, u32>,
    biomes: BTreeMap<StableId, BiomeRule>,
    dimensions: BTreeMap<StableId, DimensionType>,
    templates: BTreeMap<StableId, Template>,
}

impl Catalog {
    /// Namespaces come from the host, never from the definition being loaded.
    pub fn freeze<'a>(
        sources: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, String> {
        Self::freeze_sources(sources.into_iter().map(|(ns, json)| (ns, json, None)))
    }

    pub(crate) fn freeze_packs<'a>(
        sources: impl IntoIterator<Item = (&'a crate::packs::Manifest, &'a str)>,
    ) -> Result<Self, String> {
        Self::freeze_sources(
            sources
                .into_iter()
                .map(|(m, json)| (m.id.as_str(), json, Some(m))),
        )
    }

    fn freeze_sources<'a>(
        sources: impl IntoIterator<Item = (&'a str, &'a str, Option<&'a crate::packs::Manifest>)>,
    ) -> Result<Self, String> {
        let mut result = Self::default();
        let mut pending = BTreeMap::new();
        let mut worlds = BTreeMap::new();
        for (ns, json, manifest) in sources {
            if !crate::registry::valid_name(ns) {
                return Err(format!("invalid package {ns}"));
            }
            let pack: Package = serde_json::from_str(json).map_err(|e| format!("{ns}: {e}"))?;
            if let Some(manifest) = manifest {
                // A coincidentally enabled package must not satisfy an undeclared reference.
                let declared = |name: &str| manifest.dependencies.contains_key(name);
                let foreign = pack
                    .biomes
                    .iter()
                    .flat_map(|b| &b.targets)
                    .chain(pack.dimensions.iter().flat_map(|d| &d.biomes))
                    .chain(
                        pack.templates
                            .iter()
                            .flat_map(|t| t.instances.iter().map(|i| &i.dimension)),
                    )
                    .chain(pack.worlds.iter().map(|w| &w.dimension))
                    .chain(pack.templates.iter().flat_map(|t| &t.imports))
                    .map(StableId::package);
                if pack.requires.iter().any(|dep| !declared(dep))
                    || foreign.into_iter().any(|dep| dep != ns && !declared(dep))
                {
                    return Err(format!("undeclared world dependency in {ns}"));
                }
            }
            if pack.version == 0 || pending.insert(ns, pack).is_some() {
                return Err(format!("invalid or duplicate package {ns}"));
            }
        }
        while !pending.is_empty() {
            let ns = *pending
                .iter()
                .find(|(_, p)| p.requires.iter().all(|id| result.versions.contains_key(id)))
                .ok_or("missing or cyclic dependency")?
                .0;
            let pack = pending.remove(ns).unwrap();
            result.versions.insert(ns.to_owned(), pack.version);
            let owns = |id: &StableId, kind: &str| id.package() == ns && id.kind() == kind;
            for s in pack.structures {
                if !owns(&s.id, "structure")
                    || !s.bounded()
                    || result.structures.len() >= 128
                    || result.structures.insert(s.id.clone(), s).is_some()
                {
                    return Err("invalid structure".into());
                }
            }
            for b in pack.biomes {
                if !owns(&b.id, "biome")
                    || b.vegetation
                        .as_ref()
                        .is_some_and(|id| id.kind() != "vegetation")
                    || b.resource
                        .as_ref()
                        .is_some_and(|id| id.kind() != "resource")
                    || b.paint.as_ref().is_some_and(|p| !p.valid_ids())
                    || b.cavern
                        .is_some_and(|c| b.habitat != Habitat::Cavern || !c.valid())
                    || b.weight == 0
                    || [b.temperature, b.moisture, b.depth, b.elevation, b.variation]
                        .into_iter()
                        .flatten()
                        .any(|[l, h]| l > h)
                {
                    return Err(format!("invalid biome {}", b.id.as_str()));
                }
                if result.biomes.insert(b.id.clone(), b).is_some() {
                    return Err("duplicate biome".into());
                }
            }
            for d in pack.dimensions {
                if !d.valid_geology()
                    || d.foothills > 64
                    || ((d.wild || d.foothills > 0) && d.algorithm != Algorithm::Terrain)
                    || !d.valid_relief()
                    || !owns(&d.id, "dimension")
                    || d.bounds[0] >= d.bounds[1]
                    || result.dimensions.insert(d.id.clone(), d).is_some()
                {
                    return Err("invalid dimension".into());
                }
            }
            for world in pack.worlds {
                if !owns(&world.id, "world") || worlds.insert(world.id.clone(), world).is_some() {
                    return Err("invalid world".into());
                }
            }
            for t in pack.templates {
                if !owns(&t.id, "template")
                    || !t.instances.iter().all(|i| owns(&i.id, "world"))
                    || result.templates.insert(t.id.clone(), t).is_some()
                {
                    return Err("invalid template".into());
                }
            }
        }
        for b in result.biomes.values() {
            for target in &b.targets {
                result
                    .dimensions
                    .get_mut(target)
                    .ok_or("missing injection target")?
                    .biomes
                    .insert(b.id.clone());
            }
        }
        for d in result.dimensions.values() {
            result.relief_version = result.relief_version.max(match d.algorithm {
                Algorithm::Cavern => 4,
                Algorithm::Islands => 2,
                _ => 0,
            });
            if d.biomes.len() > 256
                || d.biomes.iter().any(|id| {
                    result
                        .biomes
                        .get(id)
                        .is_none_or(|b| b.cavern.is_some() && d.algorithm != Algorithm::Cavern)
                })
                || (d.algorithm != Algorithm::Empty && d.biomes.is_empty())
            {
                return Err(format!("missing biome in {}", d.id.as_str()));
            }
        }
        if worlds
            .values()
            .any(|w| !result.dimensions.contains_key(&w.dimension))
        {
            return Err("invalid world dimension".into());
        }
        for template in result.templates.values_mut() {
            if template
                .instances
                .iter()
                .any(|i| worlds.contains_key(&i.id))
            {
                return Err("world shadows a declared provider".into());
            }
            for id in template.imports.drain(..) {
                template
                    .instances
                    .push(worlds.get(&id).ok_or("unknown world")?.clone());
            }
            template.instances.sort_by(|a, b| a.id.cmp(&b.id));
            if template.instances.windows(2).any(|p| p[0].id == p[1].id)
                || !template.instances.iter().any(|i| i.id == template.start)
            {
                return Err("invalid template worlds".into());
            }
            for instance in &template.instances {
                let kind = result
                    .dimensions
                    .get(&instance.dimension)
                    .ok_or("missing dimension")?;
                if instance.id == template.start
                    && let Some([_, feet, _]) = template.spawn
                {
                    let [min, end] = kind.bounds;
                    if feet < min || feet.checked_add(1).is_none_or(|head| head >= end) {
                        return Err("spawn outside starting dimension".into());
                    }
                }
            }
        }
        Ok(result)
    }
    pub fn relief_version(&self) -> u8 {
        self.relief_version
    }
    pub fn dimension(&self, id: &str) -> Option<&DimensionType> {
        self.dimensions.get(id)
    }
    pub fn template(&self, id: &str) -> Option<&Template> {
        self.templates.get(id)
    }
    pub fn biome(&self, id: &str) -> Option<&BiomeRule> {
        self.biomes.get(id)
    }
    pub fn biomes(&self) -> impl Iterator<Item = &BiomeRule> {
        self.biomes.values()
    }
    pub fn manifest(&self) -> String {
        serde_json::to_string(self).expect("catalog uses only string keys")
    }
}

mod paint;
mod veins;
pub use paint::{Paint, Structure};
pub use veins::{CavernDeposits, Vein};
mod realm;
pub use realm::{Dimension, Realm, Scope};

mod sample;
pub use sample::{Environment, Sample};

mod cavern;
mod relief;
pub use cavern::{CavernBiome, CavernColumn, CavernForm, Vaults};
pub use islands::Archipelago;
mod islands;
