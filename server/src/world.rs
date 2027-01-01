use craftverse_session::Play;
use std::io::Read;

#[cfg(test)]
pub fn open(input: impl Read, seed: u64) -> Option<(Play, [u8; 66])> {
    open_mode(input, seed, true, "temporary")
}

pub fn open_mode(
    input: impl Read,
    seed: u64,
    creative: bool,
    id: &str,
) -> Option<(Play, [u8; 66])> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut selection = String::new();
    input.take(LIMIT + 1).read_to_string(&mut selection).ok()?;
    if selection.len() as u64 > LIMIT {
        return None;
    }
    let (mut play, catalog) = Play::open_host(seed, creative, &selection)?;
    if let Ok(mask) = std::env::var("CV_MASK")
        && !play.mask_materials(&mask)
    {
        return None;
    }
    play.bind_world(&format!("local:save:w{id}"))
        .then_some((play, catalog))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::process::Command;

    pub(crate) fn profile(name: &str) -> Vec<u8> {
        let result = Command::new("node")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
            .args(["--input-type=module", "-e", r#"
                import { library } from './game/client/library.ts'
                process.stdout.write(JSON.stringify(library(process.cwd(),'tests/fixtures/games.json')[process.argv[1]]))
            "#, name])
            .output().unwrap();
        assert!(result.status.success());
        result.stdout
    }

    #[test]
    fn alternate_game_palette_updates_the_live_guest_and_restores_cleanly() {
        use serde_json::Value;
        let (mut play, _) = open(&profile("coast")[..], 42).unwrap();
        let key = "player/observer";
        assert!(play.admit("world", key, "1", "", false));
        let patch = |play: &mut Play| {
            serde_json::from_str::<Value>(&play.patch_for(key, "1").unwrap()).unwrap()
        };
        let initial = patch(&mut play);
        let original = play.palette();
        let mut layer = original.clone();
        for (_, rgb) in &mut layer {
            *rgb = 0x123456;
        }
        assert!(play.apply_palette(&layer));
        let update = patch(&mut play);
        assert_eq!(update["base"], initial["revision"]);
        let edits = update["edits"].as_array().unwrap();
        assert!(!edits.is_empty() && edits.iter().all(|edit| edit[3] == 0x123456));
        let mut invalid = original.clone();
        invalid.last_mut().unwrap().0.clear();
        assert!(!play.apply_palette(&invalid));
        assert_eq!(play.palette(), layer);
        assert!(play.apply_palette(&original));
        assert_eq!(patch(&mut play)["sum"], initial["sum"]);
    }

    #[test]
    fn exclusive_edits_and_durable_transfer() {
        use crate::checkpoint::Store;
        use serde_json::{Value, json};
        let root = std::env::temp_dir().join(format!("cv-orders-{}", getrandom::u64().unwrap()));
        let bytes = profile("default");
        let init = || open(&bytes[..], 42).unwrap().0;
        let mut p = init();
        let (mut store, world) = Store::open(root.clone(), &mut p).unwrap();
        let a = "player/alpha";
        let b = "player/bravo";
        assert!(p.admit("temporary", a, "1", "", true));
        assert!(p.admit("temporary", b, "2", "", true));
        let scope = p.instance();
        let edit=json!({"n":1,"tick":0,"scope":scope,"action":{"edit":{"place":false,"item":"","target":p.target(0.,-0.48)}}}).to_string();
        assert_eq!(p.order(a, "1", &edit), "ok");
        assert_eq!(p.order(b, "2", &edit), "stale");
        p.party_tick(true);
        let snapshot = |p: &mut Play| serde_json::from_str::<Value>(&p.party_records()).unwrap();
        let before = snapshot(&mut p);
        let bag = |v: &Value, k: &str| {
            serde_json::from_str::<Value>(v[k].as_str().unwrap()).unwrap()["backpack"].clone()
        };
        let count = |v: &Value, k: &str| {
            bag(v, k)
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|s| s["count"].as_u64())
                .sum::<u64>()
        };
        let give =
            json!({"n":2,"tick":1,"scope":scope,"action":{"give":{"slot":0,"to":"2"}}}).to_string();
        assert_eq!(p.order(a, "1", &give), "ok");
        let after = snapshot(&mut p);
        assert_eq!(count(&before, a), count(&after, a) + 1);
        assert_eq!(count(&before, b) + 1, count(&after, b));
        store.save(&mut p).unwrap();
        drop(store);
        let mut restored = init();
        let (mut store, id) = Store::open(root.clone(), &mut restored).unwrap();
        assert_eq!(world, id);
        assert!(restored.admit("temporary", a, "3", "", true));
        assert!(restored.admit("temporary", b, "2", "", true));
        assert_eq!(restored.order(a, "1", &give), "denied");
        assert_eq!(restored.order(a, "3", &give), "ok");
        let altered = give.replace("\"slot\":0", "\"slot\":1");
        assert_ne!(give, altered);
        assert_eq!(restored.order(a, "3", &altered), "stale");
        let replay = snapshot(&mut restored);
        assert_eq!(bag(&replay, a), bag(&after, a));
        assert_eq!(bag(&replay, b), bag(&after, b));
        let bad = json!({"n":3,"tick":0,"scope":scope,"action":{"game":{"mode":"spectator"}}})
            .to_string();
        assert_eq!(restored.order(a, "3", &bad), "rejected");
        store.save(&mut restored).unwrap();
        drop(store);
        let mut next = init();
        let (store, id) = Store::open(root.clone(), &mut next).unwrap();
        assert_eq!(world, id);
        assert!(next.admit("temporary", a, "4", "", true));
        assert_eq!(next.order(a, "3", &bad), "denied");
        assert_eq!(next.order(a, "4", &give), "stale");
        assert_eq!(next.order(a, "4", &bad), "rejected");
        let replay = snapshot(&mut next);
        assert_eq!(bag(&replay, a), bag(&after, a));
        assert_eq!(bag(&replay, b), bag(&after, b));
        assert!(next.admit("temporary", a, "5", "", false));
        next.party_tick(true);
        assert_eq!(
            next.order(a, "5", &give.replace("\"n\":2", "\"n\":4")),
            "denied"
        );
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn shared_authority() {
        for name in ["default", "bay", "coast"] {
            let bytes = profile(name);
            let (mut play, catalog) = open(&bytes[..], 42).unwrap();
            assert_eq!(
                Play::network_catalog(std::str::from_utf8(&bytes).unwrap()).unwrap(),
                catalog
            );
            assert_eq!(
                play.command(play.epoch(), r#"{"quick":["backpack",9999]}"#),
                "rejected"
            );
            let edit = play.request_edit(0., -0.48, false, "").unwrap();
            assert_eq!(play.commit_edit(&edit), "ok");
            assert_eq!(play.commit_edit(&edit), "stale");
            if name == "coast" {
                assert!(play.instance().starts_with("coast:"));
                assert!(!play.package_lock().contains("craftverse"));
            }
        }
        assert!(open(&profile("missing")[..], 42).is_none());
        assert!(open(&b"null"[..], 42).is_none());
    }
}
