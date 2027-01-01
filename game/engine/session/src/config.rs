//! The host supplies the approved package bytes. Never deserialize grants from a save.
use super::*;
use craftverse_engine::{
    packs::{Active, Package},
    registry::Source,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PackageData {
    manifest: String,
    digest: String,
    files: BTreeMap<String, String>,
    game: Option<String>,
    // Bound into the package digest by the host. Only the UI validates and mounts these.
    #[serde(rename = "ui")]
    _ui: Option<String>,
    #[serde(rename = "creative")]
    _creative: Option<String>,
    #[serde(rename = "theme")]
    _theme: Option<String>,
    #[serde(rename = "sounds")]
    _sounds: Option<String>,
    #[serde(rename = "actions")]
    _actions: Option<String>,
    #[serde(rename = "zh")]
    _zh: Option<String>,
    #[serde(rename = "en")]
    _en: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    pub(super) root: String,
    roots: BTreeMap<String, String>,
    packages: Vec<PackageData>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BodySpec {
    pub half: i32,
    pub height: i32,
    pub eye: i32,
    pub reach: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Game {
    pub policies: Option<Vec<modes::Policy>>,
    pub circuit: Option<signal::Circuit>,
    pub combat: Option<mob::Combat>,
    pub fauna: Option<Vec<mob::Kind>>,
    pub crop: Option<crop::Crop>,
    pub fire: Option<fire::Fire>,
    pub fluid: Option<flow::Fluid>,
    pub climate: Option<climate::Climate>,
    // Packaging order only affects ephemeral mesh slots, never gameplay or the lock.
    #[serde(skip)]
    pub material_order: BTreeMap<String, usize>,
    pub build: Vec<StableId>,
    pub layers: materials::Layers,
    #[serde(default)]
    pub landmarks: Vec<landmarks::Landmark>,
    pub start: StableId,
    pub template: StableId,
    #[serde(default)]
    pub travel: Vec<StableId>,
    #[serde(rename = "returnGate")]
    pub gate: Option<StableId>,
    pub spawn: String,
    pub modes: Vec<String>,
    pub actor: BodySpec,
}
impl BodySpec {
    pub fn body(&self, feet: Block) -> Option<Aabb> {
        Aabb::new(
            feet,
            [512 - self.half, 0, 512 - self.half],
            [2 * self.half, self.height, 2 * self.half],
        )
        .ok()
    }
}
impl Selection {
    pub fn load(self) -> Option<(Active, Game)> {
        if !self.roots.contains_key(&self.root) {
            return None;
        }
        let files: Vec<Vec<_>> = self
            .packages
            .iter()
            .map(|p| {
                p.files
                    .iter()
                    .map(|(path, json)| Source { path, json })
                    .collect()
            })
            .collect();
        let packages: Vec<_> = self
            .packages
            .iter()
            .zip(&files)
            .map(|(p, files)| Package {
                manifest: &p.manifest,
                digest: &p.digest,
                source: "host:library",
                files,
            })
            .collect();
        let mut active = Active::default();
        active.activate(&packages, &self.roots).ok()?;
        let manifest = active.registry().manifest(&self.root)?;
        let locked = active.lock().packages.iter().find(|p| p.id == self.root)?;
        let root = self.packages.iter().find(|p| {
            p.digest == locked.digest
                && serde_json::from_str::<serde_json::Value>(&p.manifest)
                    .is_ok_and(|v| v["id"] == self.root)
        })?;
        let mut game: Game = serde_json::from_str(root.game.as_ref()?).ok()?;
        for (i, p) in self.packages.iter().enumerate() {
            if let Some(pin) = active
                .lock()
                .packages
                .iter()
                .find(|pin| pin.digest == p.digest)
            {
                game.material_order.insert(pin.id.clone(), i);
            }
        }
        let valid = |id: &StableId| {
            let ns = id.as_str().split_once(':').unwrap().0;
            ns == self.root || manifest.dependencies.contains_key(ns)
        };
        if !game
            .references()
            .chain(
                game.crop
                    .iter()
                    .flat_map(|c| [&c.seed.item, &c.produce.item]),
            )
            .chain(
                game.fauna
                    .iter()
                    .flatten()
                    .flat_map(|k| [&k.id, &k.drop.item]),
            )
            .chain(
                game.fauna
                    .iter()
                    .flatten()
                    .filter_map(|k| k.care.as_ref())
                    .flat_map(|c| [&c.food.item, &c.price.item, &c.goods.item]),
            )
            .chain(game.combat.iter().map(|c| &c.ammo.item))
            .chain(
                game.fauna
                    .iter()
                    .flatten()
                    .filter_map(|k| k.trial.as_ref().map(|v| &v.cost.item)),
            )
            .chain(&game.build)
            .chain(&game.travel)
            .all(valid)
            || !valid(&game.start)
            || !valid(&game.template)
        {
            return None;
        }
        Some((active, game))
    }
}
impl Game {
    pub fn validate(&self, creative: bool) -> bool {
        let a = &self.actor;
        (self
            .fluid
            .as_ref()
            .is_none_or(|f| self.climate.is_some() && f.valid()))
            && (self
                .fire
                .as_ref()
                .is_none_or(|f| self.climate.is_some() && f.valid()))
            && (modes::valid(self))
            && (1..=512).contains(&a.half)
            && (2..=4096).contains(&a.height)
            && (1..a.height).contains(&a.eye)
            && (0.1..=32.).contains(&a.reach)
            && matches!(self.spawn.as_str(), "land" | "template")
            && self
                .modes
                .iter()
                .all(|m| matches!(m.as_str(), "creative" | "survival"))
            && self
                .modes
                .iter()
                .any(|m| m == if creative { "creative" } else { "survival" })
    }
}
