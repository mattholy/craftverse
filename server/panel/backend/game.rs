//! Slot directories are published only after the host validates the selection
//! and reopens its checkpoint. The running world is never inferred from disk.
mod lifecycle;
use super::{Console, Result, packs::Packs, write};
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
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

pub type Catalog = [u8; 66];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    active: Option<String>,
    pub profiles: BTreeMap<String, String>,
    #[serde(default)]
    pub resources: Vec<Resource>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    // The network digest uses this field order and sorted stable IDs.
    pub id: StableId,
    pub version: String,
    pub colors: BTreeMap<StableId, [u8; 3]>,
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
            || library
                .resources
                .iter()
                .any(|r| !seen.insert(&r.id) || !r.valid())
            || library
                .active
                .as_ref()
                .is_some_and(|name| !library.profiles.contains_key(name))
        {
            return None;
        }
        Some(library)
    }
}
impl Resource {
    pub fn valid(&self) -> bool {
        self.id.as_str().contains(":resource:")
            && crate::members::valid_text(&self.version, 64)
            && !self.colors.is_empty()
            && self.colors.len() <= 4096
            && self.colors.keys().all(|k| k.as_str().contains(":block:"))
    }
}

const LIMIT: usize = 5;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Slot {
    // Only the slot manifest selects the committed checkpoint. A crash
    // while staging an edit must never change the current package lock.
    #[serde(default)]
    alternate: bool,
    number: usize,
    id: String,
    name: String,
    seed: String,
    mode: String,
    profile: String,
    mods: Vec<String>,
    resources: Vec<String>,
    #[serde(default)]
    shaders: Vec<String>,
}
impl Slot {
    fn pin(&mut self, packs: &Packs, library: &Library) -> Result<()> {
        if let Some(profile) = self.profile.strip_prefix("mod-")
            && !library.profiles.contains_key(&self.profile)
        {
            self.profile = format!("mod-{}", packs.pin("mod", profile)?);
        }
        for (kind, keys) in [
            ("mod", &mut self.mods),
            ("resource", &mut self.resources),
            ("shader", &mut self.shaders),
        ] {
            for key in keys {
                *key = packs.pin(kind, key)?;
            }
        }
        Ok(())
    }

    fn uses(&self, kind: &str, key: &str) -> bool {
        match kind {
            "mod" => {
                self.profile.strip_prefix("mod-") == Some(key) || self.mods.iter().any(|m| m == key)
            }
            "shader" => self.shaders.iter().any(|s| s == key),
            _ => self.resources.iter().any(|r| r == key),
        }
    }

    fn info(&self) -> Value {
        let mut value = json!(self);
        value.as_object_mut().unwrap().remove("alternate");
        value
    }
    fn valid(&self) -> bool {
        (1..=LIMIT).contains(&self.number)
            && self.id.len() == 32
            && self.id.bytes().all(|b| b.is_ascii_hexdigit())
            && self.name.trim() == self.name
            && crate::members::valid_text(&self.name, 48)
            && self.seed.len() <= 20
            && self.seed.bytes().all(|b| b.is_ascii_digit())
            && self.seed.parse::<u64>().is_ok()
            && matches!(self.mode.as_str(), "creative" | "survival")
            && self.resources.len() <= 96
            && self.shaders.len() <= 1
            && self.resources.iter().collect::<BTreeSet<_>>().len() == self.resources.len()
    }
    fn save(&self, dir: &Path) -> Result<()> {
        write(
            &dir.join("slot.json"),
            &serde_json::to_vec(self).map_err(|_| "storage")?,
        )
        .map_err(|_| "storage")
    }
}
type Palette = Vec<(String, u32)>;
struct Prepared {
    play: Play,
    selection: String,
    requirements: Value,
    catalog: Catalog,
    palette: Palette,
}
pub(super) struct Running {
    id: String,
    pub players: Arc<Players>,
    selection: String,
    requirements: Value,
    pub catalog: Catalog,
    palette: Palette,
}
pub struct Game {
    root: PathBuf,
    _lock: fs::File,
    pin: [u8; 32],
    address: String,
    seed: u64,
    library: Library,
    packs: Packs,
    lifecycle: lifecycle::Events,
    slots: BTreeMap<String, Slot>,
    pub(super) running: Option<Running>,
    pub(super) console: Arc<Console>,
}
impl Game {
    pub fn new(
        library: Library,
        seed: u64,
        pin: [u8; 32],
        address: String,
        root: PathBuf,
    ) -> Option<Self> {
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("server.lock"))
            .ok()?;
        lock.try_lock().ok()?;
        let dir = root.join("worlds");
        fs::create_dir_all(&dir).ok()?;
        let mut slots = BTreeMap::new();
        let mut occupied = BTreeSet::new();
        for entry in fs::read_dir(&dir).ok()? {
            let entry = entry.ok()?;
            let id = entry.file_name().into_string().ok()?;
            if id.starts_with('.') {
                continue;
            }
            if !entry.file_type().ok()?.is_dir() || slots.len() == LIMIT {
                return None;
            }
            let slot: Slot =
                serde_json::from_slice(&fs::read(entry.path().join("slot.json")).ok()?).ok()?;
            if !slot.valid() || slot.id != id || !occupied.insert(slot.number) {
                return None;
            }
            slots.insert(id, slot);
        }
        let packs = Packs::open(&root, &library)?;
        // Pin older single-version slots before allowing additional installs.
        // Merely opening a server never dispatches package lifecycle events.
        for slot in slots.values_mut() {
            let old = slot.info();
            slot.pin(&packs, &library).ok()?;
            if old != slot.info() {
                slot.save(&dir.join(&slot.id)).ok()?;
            }
        }
        let console = Console::open(&root)?;
        console.record("starting", "");
        console.record("idle", "");
        Some(Self {
            root,
            _lock: lock,
            pin,
            address,
            seed,
            library,
            packs,
            lifecycle: lifecycle::Events::default(),
            slots,
            running: None,
            console,
        })
    }
    fn folder(&self, id: &str) -> PathBuf {
        self.root.join("worlds").join(id)
    }
    fn slot(&self, id: &str) -> Result<&Slot> {
        self.slots.get(id).ok_or("missing")
    }
    // Called only after the durable slot publication (including any staged
    // checkpoint or live palette switch) has succeeded.
    fn publish(&mut self, id: &str, next: Option<Slot>) {
        let previous = match next {
            Some(slot) => self.slots.insert(id.into(), slot),
            None => self.slots.remove(id),
        };
        self.lifecycle
            .committed(id, &self.packs, previous.as_ref(), self.slots.get(id));
    }
    fn validate_slot(&self, slot: &Slot) -> Result<()> {
        let name = slot.name.to_lowercase();
        if !slot.valid()
            || self
                .slots
                .values()
                .any(|s| s.id != slot.id && s.name.to_lowercase() == name)
        {
            return Err("worldInvalid");
        }
        Ok(())
    }
    pub fn active(&self) -> Result<&str> {
        self.running
            .as_ref()
            .map(|r| r.id.as_str())
            .ok_or("noWorld")
    }
    pub fn players(&self) -> Result<&Arc<Players>> {
        self.running.as_ref().map(|r| &r.players).ok_or("noWorld")
    }
    pub fn requirements(&self) -> Option<Value> {
        self.running.as_ref().map(|r| r.requirements.clone())
    }
    pub fn metrics(&self) -> Value {
        self.players()
            .map_or_else(|_| json!({"uptime":0,"tps":0}), |p| p.metrics())
    }
    pub fn status(&self) -> Value {
        let slot = self.running.as_ref().map(|r| &self.slots[&r.id]);
        let mut status = if let Some(r) = &self.running {
            let mut status = r.players.snapshot();
            status["world"] = json!(
                r.players
                    .play
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .instance()
            );
            status
        } else {
            json!({"world":"","members":[],"chat":[],"online":0,"tps":0,"uptime":0})
        };
        status["active"] = json!(slot.map(|s| &s.id));
        let mut worlds = self.slots.values().collect::<Vec<_>>();
        worlds.sort_by_key(|slot| slot.number);
        status["worlds"] = Value::Array(worlds.into_iter().map(Slot::info).collect());
        status["seed"] = json!(self.seed.to_string());
        status["defaultProfile"] = json!(self.library.active.as_deref().unwrap_or("default"));
        status["profiles"] = self
            .packs
            .profiles(&self.library, slot.map(|s| s.profile.as_str()));
        status["mods"] = self.packs.mods();
        status["revisions"] = self.packs.revisions();
        status["externalKeys"] = self.packs.external_keys();
        status["lifecycle"] = self.lifecycle.snapshot();
        status["shaders"] = self.packs.shaders();
        status["address"] = json!(self.address);
        status["persistent"] = json!(true);
        status["console"] = self.console.lines();
        let resources = self.packs.resources(&self.library).map(|resource| {
            let id = resource.id.as_str();
            let key = self.packs.resource_key(resource);
            let enabled = slot.is_some_and(|s| s.uses("resource", &key));
            let compatible = self.running.as_ref().is_some_and(|r| Self::compatible(resource, &r.palette));
            json!({"id": id, "version": resource.version, "enabled": enabled, "compatible": compatible})
        });
        status["resources"] = Value::Array(resources.collect());
        status
    }
    fn compatible(r: &Resource, palette: &Palette) -> bool {
        r.colors
            .keys()
            .all(|k| palette.iter().any(|(id, _)| id == k.as_str()))
    }
    fn palette(&self, slot: &Slot, base: &Palette) -> Result<Palette> {
        let mut layers = BTreeMap::new();
        for id in &slot.resources {
            let resource = self.packs.resource(&self.library, id).ok_or("missing")?;
            if !Self::compatible(resource, base) {
                return Err("packageInvalid");
            }
            for (key, [r, g, b]) in &resource.colors {
                layers.insert(key.as_str(), u32::from_be_bytes([0, *r, *g, *b]));
            }
        }
        let mut palette = base.clone();
        for (id, color) in &mut palette {
            if let Some(rgb) = layers.get(id.as_str()) {
                *color = *rgb;
            }
        }
        Ok(palette)
    }
    fn prepare(&self, slot: &Slot) -> Result<Prepared> {
        let selection = self
            .packs
            .selection(&self.library, &slot.profile, &slot.mods)?;
        let requirements =
            self.packs
                .requirements(&self.library, &selection, &slot.resources, &slot.shaders)?;
        let (mut play, catalog) = world::open_mode(
            selection.as_bytes(),
            slot.seed.parse().map_err(|_| "worldInvalid")?,
            slot.mode == "creative",
            &slot.id,
        )
        .ok_or("worldInvalid")?;
        let palette = play.palette();
        if !play.apply_palette(&self.palette(slot, &palette)?) {
            return Err("packageInvalid");
        }
        Ok(Prepared {
            play,
            catalog,
            selection,
            requirements,
            palette,
        })
    }

    pub fn install(&mut self, args: &Value) -> Result<()> {
        self.packs.install(&self.root, &self.library, args)?;
        let file = args["files"]["manifest.cv.json"]
            .as_str()
            .or_else(|| args["files"]["manifest.json"].as_str())
            .or_else(|| args["files"]["resource.json"].as_str());
        let info = file
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .unwrap_or_default();
        self.console
            .record("install", info["id"].as_str().unwrap_or_default());
        Ok(())
    }

    pub fn package_details(&self) -> Value {
        self.packs.details()
    }
    pub fn package_files(&self, id: &str, revision: &str) -> Result<Value> {
        self.packs.export(&self.root, id, revision)
    }
    pub fn change_package(&mut self, args: &Value) -> Result<()> {
        self.packs
            .change(&self.root, &self.library, args, |kind, key| {
                self.slots.values().any(|slot| slot.uses(kind, key))
            })?;
        self.console.record(
            if args.get("files").is_some() {
                "install"
            } else {
                "uninstall"
            },
            args["id"].as_str().unwrap_or_default(),
        );
        Ok(())
    }

    pub fn create(&mut self, args: &Value, import: bool) -> Result<String> {
        if self.slots.len() >= LIMIT {
            return Err("worldLimit");
        }
        let archive = if import {
            Some(
                crate::export::import::Archive::read(args["file"].as_str().ok_or("archive")?)
                    .ok_or("archive")?,
            )
        } else {
            None
        };
        let (seed, mode) = if let Some(a) = &archive {
            (a.seed.as_str(), a.mode.as_str())
        } else {
            (
                args["seed"].as_str().ok_or("worldInvalid")?,
                args.get("mode")
                    .map_or(Ok("creative"), |v| v.as_str().ok_or("worldInvalid"))?,
            )
        };
        let ids = |key: &str| -> Result<Vec<String>> {
            args.get(key).map_or(Ok(vec![]), |v| {
                serde_json::from_value(v.clone()).map_err(|_| "worldInvalid")
            })
        };
        let id = format!(
            "{:016x}{:016x}",
            getrandom::u64().map_err(|_| "failed")?,
            getrandom::u64().map_err(|_| "failed")?
        );
        let mut slot = Slot {
            alternate: false,
            number: (1..=LIMIT)
                .find(|n| self.slots.values().all(|s| s.number != *n))
                .ok_or("worldLimit")?,
            id: id.clone(),
            name: args["name"].as_str().ok_or("worldInvalid")?.trim().into(),
            seed: seed.into(),
            mode: mode.into(),
            profile: args["profile"].as_str().ok_or("worldInvalid")?.into(),
            mods: ids("mods")?,
            resources: ids("resources")?,
            shaders: ids("shaders")?,
        };
        slot.pin(&self.packs, &self.library)?;
        self.validate_slot(&slot)?;
        let mut fresh = self.prepare(&slot)?;
        let staging = self.folder(&format!(".new-{id}"));
        fs::create_dir(&staging).map_err(|_| "storage")?;
        let publish = || -> Result<()> {
            if let Some(a) = archive {
                let records = a.validate(&mut fresh.play).ok_or("archive")?;
                Store::import(&staging, &mut fresh.play, records).ok_or("archive")?;
            } else {
                Store::open(staging.clone(), &mut fresh.play).ok_or("storage")?;
            }
            slot.save(&staging)?;
            fs::rename(&staging, self.folder(&id)).map_err(|_| "storage")
        };
        if let Err(reason) = publish() {
            let _ = fs::remove_dir_all(staging);
            return Err(reason);
        }
        self.console
            .record(if import { "import" } else { "create" }, &slot.name);
        self.publish(&id, Some(slot));
        Ok(id)
    }
    pub fn delete(&mut self, id: &str) -> Result<()> {
        let slot = self.slot(id)?;
        if self.active() == Ok(id) {
            return Err("worldActive");
        }
        let removed = self.folder(&format!(".deleted-{id}"));
        fs::rename(self.folder(id), &removed).map_err(|_| "storage")?;
        self.console.record("delete", &slot.name);
        self.publish(id, None);
        if fs::remove_dir_all(removed).is_err() {
            self.console.record("failed", "storage");
        }
        Ok(())
    }
    fn load(&self, slot: &Slot, play: &mut Play) -> Result<(Store, u64)> {
        Store::open_existing(self.folder(&slot.id), slot.alternate, play).ok_or("checkpoint")
    }

    pub fn edit(&mut self, id: &str, args: &Value) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Edit {
            id: String,
            previous: Value,
            name: String,
            profile: String,
            mods: Vec<String>,
            resources: Vec<String>,
            #[serde(default)]
            shaders: Vec<String>,
            #[serde(rename = "expectedWorld")]
            _expected_world: Option<String>,
        }
        let edit: Edit = serde_json::from_value(args.clone()).map_err(|_| "invalid")?;
        let old = self.slot(id)?;
        if edit.id != old.id || edit.previous != old.info() {
            return Err("worldChanged");
        }
        let mut next = Slot {
            name: edit.name.trim().into(),
            profile: edit.profile,
            mods: edit.mods,
            resources: edit.resources,
            shaders: edit.shaders,
            ..old.clone()
        };
        next.pin(&self.packs, &self.library)?;
        self.validate_slot(&next)?;
        let dir = self.folder(id);
        let visuals_changed = next.resources != old.resources || next.shaders != old.shaders;
        if next.profile != old.profile || next.mods != old.mods {
            if self.active() == Ok(id) {
                return Err("modsLocked");
            }
            let mut original = self.prepare(old)?;
            let mut replacement = self.prepare(&next)?;
            super::packs::same_terrain(&original.selection, &replacement.selection)?;
            let (store, _) = self.load(old, &mut original.play)?;
            store.stage_mod_change(&mut replacement.play)?;
            // Publish the new name, packages and checkpoint in one rename.
            // Until this succeeds, the previous checkpoint remains authoritative.
            next.alternate = !old.alternate;
            next.save(&dir)?;
            let _ = fs::remove_file(Store::checkpoint_path(&dir, old.alternate));
        } else if visuals_changed && self.active() == Ok(id) {
            self.apply_resources(&next)?;
        } else {
            if visuals_changed {
                self.prepare(&next)?;
            }
            next.save(&dir)?;
        }
        self.console.record("edit", &next.name);
        self.publish(id, Some(next));
        Ok(())
    }
    pub fn activate(&mut self, id: &str, restart: bool) -> Result<()> {
        let slot = self.slot(id)?;
        if (self.active() == Ok(id)) != restart {
            return Err("worldActive");
        }
        let Prepared {
            mut play,
            catalog,
            selection,
            requirements,
            palette,
        } = self.prepare(slot)?;
        let (store, world) = if restart {
            let old = self.players()?;
            let mut previous = old.play.lock().map_err(|_| "failed")?;
            let mut disk = old.store.lock().map_err(|_| "failed")?;
            play = checkpoint::reload(&mut previous, &mut disk, play).ok_or("storage")?;
            (None, old.world)
        } else {
            let (store, world) = self.load(slot, &mut play)?;
            (Some(store), world)
        };
        let players = Players::from_store(
            play,
            store,
            world,
            self.pin,
            &catalog,
            &self.folder(id),
            self.console.clone(),
        )
        .ok_or("worldInvalid")?;
        // No await during handoff. Keep the old world running until the new
        // one is ready and saving the old authority has succeeded.
        if let Some(old) = &self.running {
            old.players.shutdown()?;
            let store = old.players.store.lock().map_err(|_| "failed")?.take();
            if restart {
                *players.store.lock().map_err(|_| "failed")? = store;
            } else {
                self.console.record("stop", &self.slots[&old.id].name);
            }
        }
        self.console
            .record(if restart { "restart" } else { "start" }, &slot.name);
        players.start();
        self.running = Some(Running {
            id: id.into(),
            players,
            selection,
            requirements,
            catalog,
            palette,
        });
        Ok(())
    }
    pub fn stop(&mut self, id: &str) -> Result<()> {
        if self.active()? != id {
            return Err("missing");
        }
        let players = self.players()?;
        players.shutdown()?;
        players.store.lock().map_err(|_| "failed")?.take();
        self.running = None;
        self.console.record("stop", &self.slots[id].name);
        self.console.record("idle", "");
        Ok(())
    }
    pub fn resource(&mut self, id: &str, enabled: bool) -> Result<()> {
        let r = self.running.as_ref().ok_or("noWorld")?;
        let mut slot = self.slots[&r.id].clone();
        let key = self.packs.pin("resource", id)?;
        if !self
            .packs
            .resource(&self.library, &key)
            .is_some_and(|res| Self::compatible(res, &r.palette))
        {
            return Err("missing");
        }
        if slot.resources.contains(&key) == enabled {
            return Ok(());
        }
        slot.resources.retain(|k| k != &key);
        if enabled {
            slot.resources.push(key);
        }
        self.apply_resources(&slot)?;
        self.publish(&slot.id.clone(), Some(slot));
        self.console.record("resource", id);
        Ok(())
    }
    fn apply_resources(&mut self, slot: &Slot) -> Result<()> {
        let r = self.running.as_ref().ok_or("noWorld")?;
        let next = self.palette(slot, &r.palette)?;
        let requirements =
            self.packs
                .requirements(&self.library, &r.selection, &slot.resources, &slot.shaders)?;
        let dir = self.folder(&slot.id);
        let r = self.running.as_mut().ok_or("noWorld")?;
        let mut play = r.players.play.lock().map_err(|_| "failed")?;
        let previous = play.palette();
        if !play.apply_palette(&next) {
            return Err("packageInvalid");
        }
        if let Err(code) = slot.save(&dir) {
            play.apply_palette(&previous);
            return Err(code);
        }
        r.requirements = requirements;
        r.players.refresh_packages();
        Ok(())
    }
    pub fn save(&self, automatic: bool) -> Result<()> {
        let players = self.players()?;
        let mut play = players.play.lock().map_err(|_| "failed")?;
        let mut store = players.store.lock().map_err(|_| "failed")?;
        checkpoint::snapshot(&mut play, &mut store).ok_or("storage")?;
        self.console.record(
            if automatic { "autosave" } else { "save" },
            &self.slots[self.active()?].name,
        );
        Ok(())
    }
    pub fn export(&self, id: &str) -> Result<Vec<u8>> {
        let slot = self.slot(id)?;
        let encode = |play: &mut Play, store: &mut Option<Store>| {
            crate::export::world(play, store, &slot.seed, &slot.name, &slot.mode).ok_or("failed")
        };
        let bytes = if self.active() == Ok(id) {
            let players = self.players()?;
            let mut play = players.play.lock().map_err(|_| "failed")?;
            let mut store = players.store.lock().map_err(|_| "failed")?;
            encode(&mut play, &mut store)?
        } else {
            let mut fresh = self.prepare(slot)?;
            let (store, _) = self.load(slot, &mut fresh.play)?;
            encode(&mut fresh.play, &mut Some(store))?
        };
        self.console.record("export", &slot.name);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    #[tokio::test]
    async fn visual_edits_publish_only_valid_plans_and_survive_reopen() {
        let root = std::env::temp_dir().join(format!("cv-visuals-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        let data = world::tests::profile("coast");
        let open = || {
            Game::new(
                Library::read(&data[..]).unwrap(),
                42,
                [2; 32],
                String::new(),
                root.clone(),
            )
            .unwrap()
        };
        let mut game = open();
        for (id, dependency) in [("dawn", "coast"), ("other", "absent")] {
            let manifest = json!({
                "format":1,"id":id,"version":"1.0.0","name":id,
                "type":"shader","graph":"effects.json","dependencies":{(dependency):"*"}
            });
            game.install(&json!({"files":{
                "manifest.json":manifest.to_string(),
                "effects.json":r#"{"passes":[{"op":"bloom","input":"color","output":"glow"}]}"#
            }}))
            .unwrap();
        }
        let low = "sky:resource:low";
        let high = "sky:resource:high";
        let colors =
            json!({"format":1,"id":"sky","name":"Morning","type":"resource","version":"1.0.0"});
        for (id, color) in [(low, [1, 2, 3]), (high, [4, 5, 6])] {
            let resource = json!({"id":id,"version":"1.0.0","colors":{"coast:block:crust":color}});
            game.install(&json!({"files":{"manifest.json":colors.to_string(),"resource.json":resource.to_string()}}))
                .unwrap();
        }
        let id = game
            .create(
                &json!({"name":"Island","seed":"42","profile":"default"}),
                false,
            )
            .unwrap();
        let previous = game.slot(&id).unwrap().info();
        assert_eq!(previous["shaders"], json!([]));
        let mut legacy = previous.clone();
        legacy.as_object_mut().unwrap().remove("shaders");
        assert_eq!(
            serde_json::from_value::<Slot>(legacy).unwrap().info(),
            previous
        );
        assert!(game.requirements().is_none());
        game.activate(&id, false).unwrap();
        let before = game.requirements().unwrap();
        let mut changed = game.players().unwrap().watch_packages();
        let edit = |shaders: Value| {
            json!({
                "id":id,"name":"Island","previous":previous,"profile":"default",
                "mods":[],"resources":[low,high],"shaders":shaders
            })
        };
        for (shaders, reason) in [
            (json!(["missing"]), "missing"),
            (json!(["dawn", "other"]), "worldInvalid"),
            (json!(["other"]), "packageConflict"),
        ] {
            assert_eq!(game.edit(&id, &edit(shaders)), Err(reason));
            assert_eq!(game.requirements().unwrap(), before);
            assert!(!changed.has_changed().unwrap());
        }
        game.edit(&id, &edit(json!(["dawn"]))).unwrap();
        assert!(changed.has_changed().unwrap());
        changed.changed().await.unwrap();
        let plan = game.requirements().unwrap();
        assert_eq!(plan["packages"][1]["id"], high);
        assert_eq!(plan["packages"][2]["id"], low);
        let palette = game.players().unwrap().play.lock().unwrap().palette();
        let crust = palette.iter().find(|(id, _)| id == "coast:block:crust");
        assert_eq!(crust.map(|(_, color)| *color), Some(0x040506));
        assert_eq!(plan["packages"][3]["id"], "dawn");
        assert_eq!(plan["roots"], before["roots"]);
        let archive = STANDARD.encode(game.export(&id).unwrap());
        let copy = game
            .create(
                &json!({"name":"Copy","profile":"default","file":archive,"shaders":["dawn"]}),
                true,
            )
            .unwrap();
        assert_eq!(game.slot(&copy).unwrap().shaders, ["dawn"]);
        game.stop(&id).unwrap();
        drop(game);
        let mut game = open();
        game.activate(&id, false).unwrap();
        assert_eq!(game.requirements().unwrap(), plan);
        let changed = game.players().unwrap().watch_packages();
        let mut remove = edit(json!([]));
        remove["previous"] = game.slot(&id).unwrap().info();
        game.edit(&id, &remove).unwrap();
        assert!(changed.has_changed().unwrap());
        assert_eq!(
            game.requirements().unwrap()["packages"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        game.stop(&id).unwrap();
        drop(game);
        fs::remove_dir_all(root).unwrap();
    }
}
