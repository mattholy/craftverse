//! Serialize under the same lock as the live authority. Keep a region index even
//! for temporary worlds once a panel operation consumes Play's dirty region set.
use base64::{Engine, engine::general_purpose::STANDARD};
use craftverse_engine::packs::Lock;
use craftverse_session::Play;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

struct Disk {
    _lock: File,
    root: PathBuf,
    alternate: bool,
}

pub struct Store {
    disk: Option<Disk>,
    records: BTreeMap<String, String>,
}

fn configuration(play: &Play) -> Option<String> {
    serde_json::to_string(&(play.package_lock(), play.recipe())).ok()
}

impl Store {
    pub fn checkpoint_path(root: &Path, alternate: bool) -> PathBuf {
        root.join(if alternate {
            "world.alt.json"
        } else {
            "world.json"
        })
    }

    pub fn open(root: PathBuf, p: &mut Play) -> Option<(Self, u64)> {
        fs::create_dir_all(&root).ok()?;
        Self::load(root, false, true, p)
    }

    /// An existing slot must never regenerate its world on a missing file.
    pub fn open_existing(root: PathBuf, alternate: bool, p: &mut Play) -> Option<(Self, u64)> {
        Self::load(root, alternate, false, p)
    }

    fn load(root: PathBuf, alternate: bool, create: bool, p: &mut Play) -> Option<(Self, u64)> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("session.lock"))
            .ok()?;
        lock.try_lock().ok()?;
        let path = Self::checkpoint_path(&root, alternate);
        let mut store = Self {
            disk: Some(Disk {
                _lock: lock,
                root,
                alternate,
            }),
            records: BTreeMap::new(),
        };
        let world = if !create || path.try_exists().ok()? {
            store.records = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
            store.restore(p)?;
            store.records.get("world")?.parse().ok()?
        } else {
            let id = getrandom::u64().ok()?;
            store.records.insert("world".into(), id.to_string());
            store.records.insert("config".into(), configuration(p)?);
            store.save(p)?;
            id
        };
        Some((store, world))
    }

    pub fn import(
        root: &std::path::Path,
        p: &mut Play,
        records: BTreeMap<String, String>,
    ) -> Option<()> {
        let (mut store, _) = Self::open(root.to_owned(), p)?;
        store.records.extend(records);
        store.restore(p)?;
        store.save(p)
    }

    fn restore(&self, p: &mut Play) -> Option<()> {
        if self.records.get("config")? != &configuration(p)? {
            return None;
        }
        self.replay(p)
    }

    fn replay(&self, p: &mut Play) -> Option<()> {
        let spawn = p.player();
        for (key, data) in &self.records {
            if key != "config"
                && key != "world"
                && key != "realm"
                && key != "source"
                && !key.starts_with("player/")
                && !p.restore_region(key, data)
            {
                return None;
            }
        }
        if !p.restore_player(&spawn) {
            return None;
        }
        for (key, data) in &self.records {
            if key.starts_with("player/") {
                // An empty record means first login to admit(), never a saved player.
                if data.is_empty()
                    || !p.admit(self.records.get("world")?, key, "restore", data, false)
                {
                    return None;
                }
                p.depart(key, "restore");
            }
        }
        Some(())
    }

    /// The caller holds this stopped slot's lock and supplies a fresh Play for
    /// the same world, root and generator. Only the slot metadata can publish
    /// the staged checkpoint. A failed edit cannot change the selected file.
    pub fn stage_mod_change(&self, next: &mut Play) -> Result<(), &'static str> {
        const CONFLICT: &str = "modConflict";
        let disk = self.disk.as_ref().ok_or("storage")?;
        let (lock, recipe): (String, String) =
            serde_json::from_str(self.records.get("config").ok_or(CONFLICT)?)
                .map_err(|_| CONFLICT)?;
        let old: Lock = serde_json::from_str(&lock).map_err(|_| CONFLICT)?;
        let next_lock = next.package_lock();
        let new: Lock = serde_json::from_str(&next_lock).map_err(|_| CONFLICT)?;
        if recipe != next.recipe()
            || old.format != new.format
            || old.engine != new.engine
            || old.packages.iter().any(|pin| {
                new.packages
                    .iter()
                    // The stopped-world editor can select a different version.
                    // The same version must always retain its original digest.
                    .any(|other| other.id == pin.id && other.version == pin.version && other != pin)
            })
        {
            return Err(CONFLICT);
        }
        // Imported realm archives carry their own extension and palette locks.
        // Check the original bytes without copying ownership to a new world.
        match (self.records.get("source"), self.records.get("realm")) {
            (None, None) => (),
            (Some(source), Some(realm)) => {
                let bytes = STANDARD.decode(realm).map_err(|_| CONFLICT)?;
                if !next.check_realm(source, &next_lock, &bytes) {
                    return Err(CONFLICT);
                }
            }
            _ => return Err(CONFLICT),
        }
        self.replay(next).ok_or(CONFLICT)?;
        // Replay may normalize a player's atlas. Keep all original records
        // verbatim and update only the validated package configuration.
        let config = configuration(next).ok_or(CONFLICT)?;
        let mut records: BTreeMap<_, _> = self
            .records
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        records.insert("config", &config);
        Self::persist(&disk.root, !disk.alternate, &records).ok_or("storage")
    }

    pub fn resume(&self, mut fresh: Play) -> Option<Play> {
        self.restore(&mut fresh)?;
        Some(fresh)
    }

    pub fn save(&mut self, p: &mut Play) -> Option<()> {
        if self.records.get("config")? != &configuration(p)? {
            return None;
        }
        for region in p.take_regions() {
            self.records.insert(region.clone(), p.region(&region)?);
        }
        let players: BTreeMap<String, String> = serde_json::from_str(&p.party_records()).ok()?;
        self.records.extend(players);
        let Some(disk) = &self.disk else {
            return Some(());
        };
        Self::persist(&disk.root, disk.alternate, &self.records)
    }

    fn persist(root: &Path, alternate: bool, records: &impl serde::Serialize) -> Option<()> {
        let temp = root.join(format!(".{:016x}.tmp", getrandom::u64().ok()?));
        let mut file = BufWriter::new(File::create_new(&temp).ok()?);
        let written = serde_json::to_writer(&mut file, records).is_ok()
            && file.flush().is_ok()
            && file.get_ref().sync_all().is_ok();
        drop(file);
        if !written || fs::rename(&temp, Self::checkpoint_path(root, alternate)).is_err() {
            let _ = fs::remove_file(temp);
            return None;
        }
        #[cfg(unix)]
        File::open(root).ok()?.sync_all().ok()?;
        Some(())
    }

    /// Only game data can leave this server. Player records and internal
    /// metadata never reach the archive encoder.
    pub(super) fn realm(&self) -> Option<(&str, &str)> {
        Some((self.records.get("source")?, self.records.get("realm")?))
    }

    pub(super) fn public_records(&self) -> impl Iterator<Item = (&str, &str)> {
        self.records
            .iter()
            .filter(|(key, _)| key.starts_with("surface/") || *key == "simulation")
            .map(|(key, text)| (key.as_str(), text.as_str()))
    }
}

pub(super) fn snapshot<'a>(play: &mut Play, store: &'a mut Option<Store>) -> Option<&'a Store> {
    if store.is_none() {
        *store = Some(Store {
            disk: None,
            records: BTreeMap::from([
                ("config".into(), configuration(play)?),
                ("world".into(), getrandom::u64().ok()?.to_string()),
            ]),
        });
    }
    let store = store.as_mut()?;
    store.save(play)?;
    Some(store)
}

/// Stage a replacement before dropping the live world. A mismatched package
/// set, recipe, or failed checkpoint leaves the running Play available.
pub fn reload(play: &mut Play, store: &mut Option<Store>, fresh: Play) -> Option<Play> {
    snapshot(play, store)?.resume(fresh)
}

#[cfg(test)]
#[test]
fn replay_without_official_rules() {
    use crate::world;
    let root = std::env::temp_dir().join(format!("cv-replay-{}", getrandom::u64().unwrap()));
    let bytes = world::tests::profile("coast");
    let init = || world::open(&bytes[..], 42).unwrap().0;
    let mut solo = init();
    let mut host = init();
    let (mut store, id) = Store::open(root.clone(), &mut host).unwrap();
    assert!(Store::open(root.clone(), &mut init()).is_none());
    let key = "player/friend";
    assert!(host.admit("temporary", key, "1", "", true));
    let bad = r#"{"quick":["backpack",9999]}"#;
    let order = |n, action| {
        serde_json::json!({"scope":solo.instance(),"n":n,"tick":0,"action":action}).to_string()
    };
    let dig = order(
        1,
        serde_json::json!({"edit":{"target":solo.target(0.,-0.48),"place":false,"item":""}}),
    );
    let invalid = order(
        2,
        serde_json::json!({"game":serde_json::from_str::<serde_json::Value>(bad).unwrap()}),
    );
    let event = solo.request_edit(0., -0.48, false, "").unwrap();
    assert_eq!(solo.commit_edit(&event), host.order(key, "1", &dig));
    host.party_tick(true);
    assert_eq!(
        solo.command(solo.epoch(), bad),
        host.order(key, "1", &invalid)
    );
    store.save(&mut host).unwrap();
    drop(store);
    let mut restart = init();
    let (lock, restored) = Store::open(root.clone(), &mut restart).unwrap();
    assert_eq!(id, restored);
    for region in solo.take_regions() {
        assert_eq!(restart.region(&region), solo.region(&region))
    }
    assert!(restart.admit("temporary", key, "2", "", true));
    assert_eq!(restart.order(key, "2", &dig), "stale");
    assert_eq!(restart.order(key, "2", &invalid), "rejected");
    drop(lock);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
mod mod_changes {
    use super::*;
    use crate::world;
    use serde_json::{Value, json};

    fn open(profile: &[u8]) -> Play {
        world::open(profile, 42).unwrap().0
    }

    #[test]
    fn edits_preserve_the_world_members_and_journal_in_both_directions() {
        let root = std::env::temp_dir().join(format!("cv-edit-{}", getrandom::u64().unwrap()));
        let default = world::tests::profile("default");
        let bay = world::tests::profile("bay");
        let primary = Store::checkpoint_path(&root, false);
        let alternate = Store::checkpoint_path(&root, true);
        let mut play = open(&default);
        let (mut store, id) = Store::open(root.clone(), &mut play).unwrap();
        drop(store);
        assert!(Store::open_existing(root.clone(), true, &mut open(&bay)).is_none());
        assert!(!alternate.exists());
        (store, _) = Store::open_existing(root.clone(), false, &mut play).unwrap();

        // A brand new world can gain a data pack without creating a second identity.
        let fresh = fs::read(&primary).unwrap();
        store.stage_mod_change(&mut open(&bay)).unwrap();
        assert_eq!(fs::read(&primary).unwrap(), fresh);
        assert!(Store::open_existing(root.clone(), true, &mut open(&bay)).is_none());
        let first = "player/alpha";
        let second = "player/bravo";
        assert!(play.admit(&id.to_string(), first, "1", "", true));
        assert!(play.admit(&id.to_string(), second, "2", "", true));
        let give =
            json!({"n":1,"tick":0,"scope":play.instance(),"action":{"give":{"slot":0,"to":"2"}}});
        assert_eq!(play.order(first, "1", &give.to_string()), "ok");
        play.party_tick(true);
        let dig = play.request_edit(0., -0.48, false, "").unwrap();
        assert_eq!(play.commit_edit(&dig), "ok");
        store.save(&mut play).unwrap();
        let saved = fs::read(&primary).unwrap();
        let mut expected = store.records.clone();
        assert!(expected.keys().any(|k| k.starts_with("surface/")));
        assert_ne!(expected[first], expected[second]);
        let mut next = open(&bay);
        store.stage_mod_change(&mut next).unwrap();
        assert_eq!(fs::read(&primary).unwrap(), saved);
        expected.insert("config".into(), configuration(&next).unwrap());
        drop(store);

        let mut switched = open(&bay);
        let (mut store, loaded) = Store::open_existing(root.clone(), true, &mut switched).unwrap();
        assert_eq!(loaded, id);
        assert_eq!(store.records, expected);
        assert!(switched.admit(&id.to_string(), first, "3", "", true));
        assert_eq!(switched.last_order(first, "3"), Some(1));
        switched.party_tick(true);
        store.save(&mut switched).unwrap();
        assert_eq!(fs::read(&primary).unwrap(), saved);
        let updated = fs::read(&alternate).unwrap();
        expected = store.records.clone();
        let mut reverted = open(&default);
        store.stage_mod_change(&mut reverted).unwrap();
        expected.insert("config".into(), configuration(&reverted).unwrap());
        drop(store);
        let (store, loaded) =
            Store::open_existing(root.clone(), false, &mut open(&default)).unwrap();
        assert_eq!(loaded, id);
        assert_eq!(store.records, expected);
        assert_eq!(fs::read(&alternate).unwrap(), updated);
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuse_missing_block_or_item_and_leave_the_selected_checkpoint_untouched() {
        let root = std::env::temp_dir().join(format!("cv-refuse-{}", getrandom::u64().unwrap()));
        let default = world::tests::profile("default");
        let bay = world::tests::profile("bay");
        let primary = Store::checkpoint_path(&root, false);
        let alternate = Store::checkpoint_path(&root, true);
        let mut play = open(&bay);
        let (mut store, id) = Store::open(root.clone(), &mut play).unwrap();

        let mut changed: Value = serde_json::from_slice(&bay).unwrap();
        changed["packages"][0]["digest"] = json!("0".repeat(64));
        assert_eq!(
            store.stage_mod_change(&mut open(changed.to_string().as_bytes())),
            Err("modConflict")
        );
        assert_eq!(
            store.stage_mod_change(&mut world::open(&default[..], 43).unwrap().0),
            Err("modConflict")
        );
        store
            .records
            .insert("realm".into(), STANDARD.encode(b"bad archive"));
        assert_eq!(
            store.stage_mod_change(&mut open(&default)),
            Err("modConflict")
        );
        store.records.insert("source".into(), "source".into());
        assert_eq!(
            store.stage_mod_change(&mut open(&default)),
            Err("modConflict")
        );
        store.records.remove("realm");
        store.records.remove("source");
        fs::create_dir(&alternate).unwrap();
        let original = fs::read(&primary).unwrap();
        assert_eq!(store.stage_mod_change(&mut open(&default)), Err("storage"));
        assert_eq!(fs::read(&primary).unwrap(), original);
        fs::remove_dir(&alternate).unwrap();

        // Isolate each reference: either an inventory or a modified terrain cell
        // is sufficient to prevent disabling its defining package.
        let key = "player/alpha";
        let mut sample = open(&bay);
        assert!(sample.admit(&id.to_string(), key, "1", "", true));
        let mut record: Value = serde_json::from_str(
            serde_json::from_str::<Value>(&sample.party_records()).unwrap()[key]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        record["backpack"][0] = json!({"item":"bay:item:brick","count":1});
        assert!(play.admit(&id.to_string(), key, "1", &record.to_string(), true));
        store.save(&mut play).unwrap();
        let saved = fs::read(&primary).unwrap();
        assert_eq!(
            store.stage_mod_change(&mut open(&default)),
            Err("modConflict")
        );
        assert_eq!(fs::read(&primary).unwrap(), saved);
        assert!(!alternate.exists());
        drop(store);
        let (store, restored) = Store::open_existing(root.clone(), false, &mut open(&bay)).unwrap();
        assert_eq!(restored, id);
        drop(store);
        let other = root.join("other");
        let mut building = open(&bay);
        let (mut store, _) = Store::open(other.clone(), &mut building).unwrap();
        let event = building
            .request_edit(0., -0.48, true, "bay:item:brick")
            .unwrap();
        assert_eq!(building.commit_edit(&event), "ok");
        store.save(&mut building).unwrap();
        let saved = fs::read(Store::checkpoint_path(&other, false)).unwrap();
        assert_eq!(
            store.stage_mod_change(&mut open(&default)),
            Err("modConflict")
        );
        assert_eq!(
            fs::read(Store::checkpoint_path(&other, false)).unwrap(),
            saved
        );
        assert!(!Store::checkpoint_path(&other, true).exists());
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }
}
