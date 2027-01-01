//! Optional development world directory. Serialize under the same lock as the live authority.
use craftverse_session::Play;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::PathBuf,
};

pub struct Store {
    _lock: File,
    root: PathBuf,
    records: BTreeMap<String, String>,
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
        let mut store = Self {
            _lock: lock,
            root,
            records: BTreeMap::new(),
        };
        let path = store.root.join("world.json");
        let config = serde_json::to_string(&(p.package_lock(), p.recipe())).ok()?;
        let world = if path.try_exists().ok()? {
            store.records = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
            if store.records.get("config")? != &config {
                return None;
            }
            let spawn = p.player();
            for (key, data) in &store.records {
                if key != "config"
                    && key != "world"
                    && !key.starts_with("player/")
                    && !p.restore_region(key, data)
                {
                    return None;
                }
            }
            if !p.restore_player(&spawn) {
                return None;
            }
            for (key, data) in &store.records {
                if key.starts_with("player/") {
                    if !p.admit("temporary", key, "restore", data, false) {
                        return None;
                    }
                    p.depart(key, "restore");
                }
            }
            store.records.get("world")?.parse().ok()?
        } else {
            let id = getrandom::u64().ok()?;
            store.records.insert("world".into(), id.to_string());
            store.records.insert("config".into(), config);
            store.save(p)?;
            id
        };
        Some((store, world))
    }
    pub fn save(&mut self, p: &mut Play) -> Option<()> {
        for region in p.take_regions() {
            self.records.insert(region.clone(), p.region(&region)?);
        }
        let players: BTreeMap<String, String> = serde_json::from_str(&p.party_records()).ok()?;
        self.records.extend(players);
        let temp = self
            .root
            .join(format!(".{:016x}.tmp", getrandom::u64().ok()?));
        let mut file = File::create_new(&temp).ok()?;
        file.write_all(&serde_json::to_vec(&self.records).ok()?)
            .ok()?;
        file.sync_all().ok()?;
        fs::rename(temp, self.root.join("world.json")).ok()?;
        #[cfg(unix)]
        File::open(&self.root).ok()?.sync_all().ok()?;
        Some(())
    }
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
