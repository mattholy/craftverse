//! Serialize under the same lock as the live authority. Keep a region index even
//! for temporary worlds once a panel operation consumes Play's dirty region set.
use craftverse_session::Play;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};

struct Disk {
    _lock: File,
    root: PathBuf,
}

pub struct Store {
    disk: Option<Disk>,
    records: BTreeMap<String, String>,
}

fn configuration(play: &Play) -> Option<String> {
    serde_json::to_string(&(play.package_lock(), play.recipe())).ok()
}

impl Store {
    pub fn open(root: PathBuf, p: &mut Play) -> Option<(Self, u64)> {
        fs::create_dir_all(&root).ok()?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("session.lock"))
            .ok()?;
        lock.try_lock().ok()?;
        let path = root.join("world.json");
        let mut store = Self {
            disk: Some(Disk { _lock: lock, root }),
            records: BTreeMap::new(),
        };
        let world = if path.try_exists().ok()? {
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
                if !p.admit(self.records.get("world")?, key, "restore", data, false) {
                    return None;
                }
                p.depart(key, "restore");
            }
        }
        Some(())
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
        let temp = disk
            .root
            .join(format!(".{:016x}.tmp", getrandom::u64().ok()?));
        let mut file = BufWriter::new(File::create_new(&temp).ok()?);
        let written = serde_json::to_writer(&mut file, &self.records).is_ok()
            && file.flush().is_ok()
            && file.get_ref().sync_all().is_ok();
        drop(file);
        if !written || fs::rename(&temp, disk.root.join("world.json")).is_err() {
            let _ = fs::remove_file(temp);
            return None;
        }
        #[cfg(unix)]
        File::open(&disk.root).ok()?.sync_all().ok()?;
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
