//! Operator-selected local bundles only. Switching a bundle parks its own world;
//! no HTTP input becomes a file path, package payload, or executable command.
use super::{Result, write};
use crate::{
    checkpoint::{self, Store},
    players::Players,
    world,
};
use craftverse_engine::registry::StableId;
use craftverse_session::Play;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

pub type Catalog = [u8; 66];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    active: Option<String>,
    profiles: BTreeMap<String, String>,
    #[serde(default)]
    resources: Vec<Resource>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Resource {
    id: StableId,
    version: String,
    colors: BTreeMap<StableId, [u8; 3]>,
}
impl Library {
    pub fn read(input: impl Read) -> Option<Self> {
        const LIMIT: u64 = 64 * 1024 * 1024;
        let mut data = String::new();
        input.take(LIMIT + 1).read_to_string(&mut data).ok()?;
        if data.len() as u64 > LIMIT {
            return None;
        }
        // Direct --serve callers may still supply one trusted selection.
        let library = serde_json::from_str(&data).unwrap_or_else(|_| Self {
            active: Some("default".into()),
            profiles: BTreeMap::from([("default".into(), data)]),
            resources: vec![],
        });
        let mut seen = BTreeSet::new();
        if library.profiles.len() > 32
            || library.profiles.keys().any(|id| {
                id.is_empty()
                    || id.len() > 64
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            })
            || library.resources.len() > 32
            || library.resources.iter().any(|r| {
                !seen.insert(&r.id)
                    || !r.id.as_str().contains(":resource:")
                    || r.version.is_empty()
                    || r.colors.is_empty()
                    || r.colors.len() > 4096
                    || r.colors.keys().any(|k| !k.as_str().contains(":block:"))
            })
        {
            return None;
        }
        Some(library)
    }
    fn open(&self, id: &str, seed: u64) -> Option<(Play, Catalog)> {
        world::open(self.profiles.get(id)?.as_bytes(), seed)
    }
}
#[derive(Serialize, Deserialize, Clone)]
struct Settings {
    home: String,
    active: String,
    enabled: BTreeSet<String>,
}
impl Settings {
    fn save(&self, dir: &Path) -> Result<()> {
        write(
            &dir.join("profiles.json"),
            &serde_json::to_vec(self).map_err(|_| "failed")?,
        )
        .map_err(|_| "failed")
    }
}
pub struct Game {
    pub players: Arc<Players>,
    pub catalog: Catalog,
    pub address: String,
    pub seed: u64,
    pin: [u8; 32],
    library: Library,
    profiles: Vec<Value>,
    settings: Settings,
    parked: BTreeMap<String, (Store, u64)>,
    palette: Vec<(String, u32)>,
}
fn folder(name: &str) -> Option<PathBuf> {
    // Encode the profile name to avoid case-insensitive collisions and device names.
    env::var_os("CV_WORLD_DIR").map(|root| {
        PathBuf::from(root)
            .join("profiles")
            .join(name.bytes().map(|b| format!("{b:02x}")).collect::<String>())
    })
}
fn load(id: &str, play: &mut Play) -> Option<(Option<Store>, u64)> {
    match folder(id) {
        Some(dir) => {
            let (store, world) = Store::open(dir, play)?;
            Some((Some(store), world))
        }
        None => Some((None, getrandom::u64().ok()?)),
    }
}
impl Game {
    pub fn new(
        library: Library,
        seed: u64,
        pin: [u8; 32],
        address: String,
        dir: &Path,
    ) -> Option<Self> {
        let initial = library.active.clone().unwrap_or_else(|| "default".into());
        let path = dir.join("profiles.json");
        let mut settings: Settings = if path.try_exists().ok()? {
            serde_json::from_slice(&fs::read(path).ok()?).ok()?
        } else {
            Settings {
                home: initial.clone(),
                active: initial,
                enabled: BTreeSet::new(),
            }
        };
        if let Some(name) = &library.active {
            settings.active = name.clone();
        }
        let active = &settings.active;
        let (mut play, catalog) = library.open(active, seed)?;
        let palette = play.palette();
        let profiles = library
            .profiles
            .iter()
            .filter_map(|(id, data)| {
                if id != active {
                    Play::network_catalog(data)?;
                }
                let doc: Value = serde_json::from_str(data).ok()?;
                let mut packages = Vec::new();
                for package in doc["packages"].as_array()? {
                    let manifest: Value =
                        serde_json::from_str(package["manifest"].as_str()?).ok()?;
                    packages.push(json!({
                        "id": manifest["id"],
                        "version": manifest["version"],
                        "digest": package["digest"],
                    }));
                }
                Some(json!({"id": id, "packages": packages}))
            })
            .collect();
        let players = if active == &settings.home {
            Players::new(play, pin, &catalog, dir)?
        } else {
            let (store, world) = load(active, &mut play)?;
            Players::from_store(
                play,
                store,
                world,
                pin,
                &catalog,
                dir,
                tokio::sync::watch::channel(()).0,
            )?
        };
        settings.save(dir).ok()?;
        let game = Self {
            players,
            catalog,
            address,
            pin,
            library,
            profiles,
            settings,
            seed,
            palette,
            parked: BTreeMap::new(),
        };
        game.apply(&game.settings).ok()?;
        Some(game)
    }
    pub fn status(&self) -> Value {
        let mut status = self.players.snapshot();
        let mut profiles = self.profiles.clone();
        for p in &mut profiles {
            p["active"] = json!(p["id"] == self.settings.active);
        }
        status["profiles"] = json!(profiles);
        status["address"] = json!(self.address);
        status["world"] = json!(
            self.players
                .play
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .instance()
        );
        status["persistent"] = json!(env::var_os("CV_WORLD_DIR").is_some());
        let resources: Vec<_> = self
            .library
            .resources
            .iter()
            .filter(|resource| self.compatible(resource))
            .map(|resource| {
                json!({
                    "id": resource.id,
                    "version": resource.version,
                    "enabled": self.settings.enabled.contains(resource.id.as_str()),
                })
            })
            .collect();
        status["resources"] = Value::Array(resources);
        status
    }
    fn compatible(&self, r: &Resource) -> bool {
        r.colors
            .keys()
            .all(|k| self.palette.iter().any(|(id, _)| id == k.as_str()))
    }
    fn apply(&self, settings: &Settings) -> Result<()> {
        let mut layers = BTreeMap::new();
        for resource in &self.library.resources {
            if settings.enabled.contains(resource.id.as_str()) && self.compatible(resource) {
                for (key, [r, g, b]) in &resource.colors {
                    layers.insert(key.as_str(), u32::from_be_bytes([0, *r, *g, *b]));
                }
            }
        }
        let mut palette = self.palette.clone();
        for (id, color) in &mut palette {
            if let Some(rgb) = layers.get(id.as_str()) {
                *color = *rgb;
            }
        }
        self.players
            .play
            .lock()
            .map_err(|_| "failed")?
            .apply_palette(&palette)
            .then_some(())
            .ok_or("failed")
    }
    pub fn resource(&mut self, dir: &Path, id: &str, enabled: bool) -> Result<()> {
        if !self
            .library
            .resources
            .iter()
            .any(|r| r.id.as_str() == id && self.compatible(r))
        {
            return Err("missing");
        }
        let mut next = self.settings.clone();
        if enabled {
            next.enabled.insert(id.into());
        } else {
            next.enabled.remove(id);
        }
        next.save(dir)?;
        self.apply(&next)?;
        self.settings = next;
        Ok(())
    }
    pub fn restart(&mut self, dir: &Path, profile: Option<&str>) -> Result<()> {
        let mut next = self.settings.clone();
        if let Some(id) = profile {
            next.active = id.to_owned();
        }
        let id = &next.active;
        let (mut fresh, catalog) = self.library.open(id, self.seed).ok_or("missing")?;
        let same = id == &self.settings.active;
        let old = &self.players;
        let mut added = None;
        let world = if same {
            let mut play = old.play.lock().map_err(|_| "failed")?;
            let mut store = old.store.lock().map_err(|_| "failed")?;
            fresh = checkpoint::reload(&mut play, &mut store, fresh).ok_or("failed")?;
            old.world
        } else {
            let world = if let Some((parked, world)) = self.parked.get(id) {
                fresh = parked.resume(fresh).ok_or("failed")?;
                *world
            } else {
                let (store, world) = if id == &next.home
                    && let Some(path) = env::var_os("CV_WORLD_DIR")
                {
                    let (store, world) = Store::open(path.into(), &mut fresh).ok_or("failed")?;
                    (Some(store), world)
                } else {
                    load(id, &mut fresh).ok_or("failed")?
                };
                added = store;
                world
            };
            self.save()?;
            world
        };
        let palette = fresh.palette();
        let players = Players::from_store(
            fresh,
            None,
            world,
            self.pin,
            &catalog,
            dir,
            old.changes.clone(),
        )
        .ok_or("failed")?;
        // The game and control plane run on one executor. No simulation tick or
        // admission can interleave between saving the old game and swapping it.
        next.save(dir)?;
        if old.shutdown().is_err() {
            self.settings.save(dir)?;
            return Err("failed");
        }
        let previous = old.store.lock().map_err(|_| "failed")?.take();
        *players.store.lock().map_err(|_| "failed")? = if same {
            previous
        } else {
            self.parked.insert(
                self.settings.active.clone(),
                (previous.ok_or("failed")?, old.world),
            );
            self.parked.remove(id).map(|(store, _)| store).or(added)
        };
        self.settings = next;
        self.palette = palette;
        self.players = players;
        self.catalog = catalog;
        self.apply(&self.settings)?;
        self.players.start();
        Ok(())
    }
    pub fn save(&self) -> Result<()> {
        let mut play = self.players.play.lock().map_err(|_| "failed")?;
        let mut store = self.players.store.lock().map_err(|_| "failed")?;
        checkpoint::snapshot(&mut play, &mut store).ok_or("failed")?;
        Ok(())
    }
    pub fn export(&self) -> Result<Vec<u8>> {
        let mut play = self.players.play.lock().map_err(|_| "failed")?;
        let mut store = self.players.store.lock().map_err(|_| "failed")?;
        crate::export::world(&mut play, &mut store, self.seed).ok_or("failed")
    }
}
