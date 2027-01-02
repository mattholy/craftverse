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
    #[serde(rename = "sprintSpeed")]
    pub sprint_speed: Option<u8>,
    #[serde(rename = "crouchSpeed")]
    pub crouch_speed: Option<u8>,
    #[serde(rename = "crouchHeight")]
    crouch_height: Option<i32>,
    #[serde(rename = "crawlHeight")]
    crawl_height: Option<i32>,
    #[serde(rename = "crawlSpeed")]
    crawl_speed: Option<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Game {
    #[serde(default)]
    pub physics: dynamics::Physics,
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
    #[serde(default, rename = "cavernFeatures")]
    pub cavern_features: Vec<landmarks::CavernFeature>,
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
    pub fn height_for(&self, posture: Posture) -> i32 {
        match posture {
            Posture::Stand => self.height,
            Posture::Crouch => self.crouch_height.unwrap_or((self.height * 5 / 6).max(2)),
            Posture::Crawl => self
                .crawl_height
                .unwrap_or_else(|| self.height_for(Posture::Crouch).min(614)),
        }
    }
    pub fn crouch_speed(&self) -> u8 {
        self.crouch_speed.unwrap_or(32)
    }
    pub fn crawl_speed(&self) -> u8 {
        self.crawl_speed
            .unwrap_or_else(|| self.crouch_speed().min(16))
    }
    pub fn eye_for(&self, height: i32) -> i32 {
        (self.eye * height / self.height).max(1)
    }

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
            id.package() == self.root || manifest.dependencies.contains_key(id.package())
        };
        // Entity declarations belong to the defining package. Other gameplay
        // references may also point to a directly declared dependency.
        if game
            .fauna
            .iter()
            .flatten()
            .any(|k| k.id.package() != self.root)
            || !game
                .block_references()
                .chain(game.grove_biomes())
                .chain(
                    game.crop
                        .iter()
                        .flat_map(|c| [&c.seed.item, &c.produce.item]),
                )
                .chain(game.fauna.iter().flatten().flat_map(|k| {
                    std::iter::once(&k.drop.item).chain(k.extra_drop.iter().map(|s| &s.item))
                }))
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
            && self.physics.valid()
            && (modes::valid(self))
            && (1..=512).contains(&a.half)
            && (2..=4096).contains(&a.height)
            && (1..a.height).contains(&a.eye)
            && (2..=a.height).contains(&a.height_for(Posture::Crouch))
            && (2..=a.height_for(Posture::Crouch).min(UNIT)).contains(&a.height_for(Posture::Crawl))
            && (1..=a.crouch_speed()).contains(&a.crawl_speed())
            && a.sprint_speed.is_none_or(|v| (79..=210).contains(&v))
            && a.crouch_speed.is_none_or(|v| (1..78).contains(&v))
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

#[test]
fn distinct_kinds_share_a_local_name_without_crossing_authority_or_storage() {
    use serde_json::{Value, json};
    let mut selection = ecology::tests::selection();
    let mut game: Value =
        serde_json::from_str(selection["packages"][0]["game"].as_str().unwrap()).unwrap();
    game["fauna"][0]["id"] = json!("shoal:entity:salt_brick");
    selection["packages"][0]["game"] = json!(game.to_string());
    let open = |s: &Value| Play::open(42, true, &s.to_string());
    let mut p = open(&selection).unwrap();
    let item = "shoal:item:salt_brick";
    let block = "shoal:block:salt_brick";
    assert_eq!(p.materials.build[0].0.as_str(), item);
    assert_eq!(p.bind_tiles(&[item.into(), block.into()]), 1);
    assert_eq!(p.item_tiles()[0], 2);
    assert!(p.bind_world("local:save:typed_ids"));
    assert!(p.request_edit(0., -0.48, true, block).is_none());
    let event = p.request_edit(0., -0.48, true, item).unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    let mut restored = open(&selection).unwrap();
    let mut seen = false;
    for key in p.take_regions() {
        let record = p.region(&key).unwrap();
        if key.starts_with("surface/") {
            assert!(record.contains(block));
            assert!(!restored.restore_region(&key, &record.replace(block, item)));
            seen = true;
        }
        assert!(restored.restore_region(&key, &record));
    }
    assert!(seen && restored.restore_player(&p.player()));
    let hit = restored.pick(0., -0.48).unwrap().block;
    assert_eq!(restored.block_name(hit.0).unwrap().as_str(), block);

    // Enabling an add-on cannot retroactively grant the root a dependency on it.
    let mut undeclared = game.clone();
    undeclared["landmarks"][0]["cluster"]["biomes"] = json!(["dune:biome:ridge"]);
    selection["packages"][0]["game"] = json!(undeclared.to_string());
    assert!(open(&selection).is_none());
    for (field, id) in [
        ("/build/0", block),
        ("/layers/base", item),
        ("/fauna/0/id", item),
        ("/fauna/0/id", "dune:entity:salt_brick"),
        ("/travel/0", "shoal:dimension:shore"),
    ] {
        let mut invalid = game.clone();
        *invalid.pointer_mut(field).unwrap() = json!(id);
        selection["packages"][0]["game"] = json!(invalid.to_string());
        assert!(open(&selection).is_none(), "{field} {id}");
    }
}
