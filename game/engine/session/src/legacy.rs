//! Captured from the browser before pack-based play. Never derive the input from today's writer.
use super::*;
use serde_json::{Value, json};

pub(super) fn p10(creative: bool) -> Play {
    let pack = craftverse_content::official_package("fixture");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../content/history/p10/data/blocks");
    let mut files = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .map(|path| {
            (
                format!(
                    "data/blocks/{}",
                    path.file_name().unwrap().to_str().unwrap()
                ),
                std::fs::read_to_string(path).unwrap(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    files.insert(
        "data/worldgen.json".to_string(),
        include_str!("../../../content/history/p10/world.json").to_string(),
    );
    files.insert(
        "data/workshop.json".to_string(),
        include_str!("../../../content/history/p10/data/workshop.json").to_string(),
    );
    let selection = json!({"root":"craftverse","roots":{"craftverse":"*"},"packages":[{
        "manifest":pack.manifest, "digest":pack.digest,
        "game":include_str!("../../../content/history/p10/game.json"), "files":files
    }]});
    Play::open(42, creative, &selection.to_string()).unwrap()
}

const EXPORT: &[u8] = include_bytes!("../../../../tests/fixtures/workshop-v12.cvworld");

fn frame<'a>(bytes: &mut &'a [u8]) -> &'a str {
    let (len, rest) = bytes.split_at(4);
    let (raw, rest) = rest.split_at(u32::from_be_bytes(len.try_into().unwrap()) as usize);
    *bytes = rest;
    std::str::from_utf8(raw).unwrap()
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn v12_browser_export_restores_and_finishes_once() {
    let mut bytes = EXPORT;
    let envelope = parse(frame(&mut bytes));
    assert_eq!(envelope["format"], "CVWORLD/1");
    assert_eq!(envelope["mode"], "migration");
    let header = parse(envelope["head"].as_str().unwrap());
    let save = &header["save"];
    let player = parse(frame(&mut bytes));
    let edits = frame(&mut bytes);
    assert!(bytes.is_empty());
    let key = "surface/-128/-64";
    assert!(save["records"][key].is_string());
    assert_eq!(player["slots"], json!([0, 1, 2, 3, 4, 5, 6, 9, 8]));
    assert_eq!(player["selected"], 7);
    let mut p = p10(true);
    assert_eq!(save["recipe"], p.legacy_recipe().unwrap());
    assert_eq!(parse(&p.legacy_recipe().unwrap())["version"], 12);
    assert!(
        p.upgrade_region(&edits.replace("lamp", "unknown"))
            .is_none()
    );
    assert!(p.upgrade_region(&edits.replace(":15", ":14")).is_none());
    assert!(!p.restore_region(key, edits));
    let upgraded = p.upgrade_region(edits).unwrap();
    assert!(!p.restore_region(key, &upgraded.replace("up", "sideways")));
    assert!(!p.restore_region(key, &upgraded.replace("overworld", "other")));
    assert!(p.restore_region(key, &upgraded));
    assert_eq!(p.region(key), Some(upgraded));
    assert!(p.restore_player(player["body"].as_str().unwrap()));
    assert_eq!(p.target(0., -0.48), [-2037., 100., -1016., -1., 0., 0.]);
    let raw = json!({"backpack":player["backpack"],"workshop":player["workshop"]});
    assert!(!p.restore_items(&raw.to_string()));
    // The v12 browser importer upgrades stack IDs before invoking the
    // current host. Keep this historical binary unchanged.
    let items = parse(
        &raw.to_string()
            .replace(r#""item":"craftverse:"#, r#""item":"craftverse:item:"#),
    );
    assert!(p.restore_items(&items.to_string()));
    assert_eq!(parse(&p.items()), items);
    assert_eq!(items["workshop"]["kiln"]["elapsed"], 24);
    let mut invalid = items.clone();
    invalid["workshop"]["kiln"]["elapsed"] = json!(180);
    assert!(!p.restore_items(&invalid.to_string()));
    assert_eq!(parse(&p.items()), items);
    for _ in 0..155 {
        p.step(0., 0., 0., false, false, false);
    }
    let before = parse(&p.items());
    assert_eq!(before["workshop"]["kiln"]["elapsed"], 179);
    assert!(before["workshop"]["kiln"]["output"].is_null());
    p.step(0., 0., 0., false, false, false);
    assert!(p.inventory_action(r#""collect""#));
    assert!(!p.inventory_action(r#""collect""#));
    let after = parse(&p.items());
    assert_eq!(
        after["backpack"][2],
        json!({"item":"craftverse:item:brick","count":1})
    );
    assert_eq!(
        after["workshop"]["kiln"]["slots"],
        json!([{"item":"craftverse:item:soil","count":7},null])
    );
}

#[test]
fn v12_seed_42_preserves_landmarks_and_open_space() {
    let p = p10(true);
    // Read actual generated cells, independent of how a template describes each shape.
    for (xyz, expected) in [
        ([-1994, 107, -1023], Some("cedar")),
        ([-1994, 106, -1023], None),
        ([-1994, 108, -1023], Some("brick")),
        ([-1996, 106, -1006], Some("rock")),
        ([-1994, 108, -1004], Some("grass")),
        ([-1978, 113, -1034], Some("lamp")),
        ([-1977, 119, -1033], Some("brick")),
        ([-2040, 100, -1000], Some("cedar")),
        ([-2041, 106, -1001], Some("leaves")),
    ] {
        let block = Block(xyz);
        let pos = ChunkPos::from(block);
        let (section, local) = block.split();
        let sections = p.sections(pos, &p.columns(pos));
        let cell = sections.get(&section.0[1]).and_then(|s| s.get(local));
        assert_eq!(
            cell.map(|v| p.materials.entries[v.id.index() as usize].state.id.name()),
            expected,
            "{xyz:?}"
        );
    }
}

#[test]
fn package_order_changes_runtime_slots_but_not_the_journal() {
    let pack = craftverse_content::official_package("content");
    let base = json!({
        "manifest":pack.manifest,"digest":pack.digest,
        "game":include_str!("../../../content/game.json"),
        "files":pack.files.iter().map(|s|(s.path,s.json)).collect::<BTreeMap<_,_>>()
    });
    let addon = json!({
        "manifest":include_str!("../../../../tests/fixtures/packs/bay/manifest.json"),
        "digest":"extension","files":{
            "data/workshop.json":include_str!("../../../../tests/fixtures/packs/bay/data/workshop.json"),
            "data/blocks/brick.json":include_str!("../../../../tests/fixtures/packs/bay/data/blocks/brick.json")
        }
    });
    let open = |a: &Value, b: &Value| {
        let selection =
            json!({"root":"craftverse","roots":{"bay":"*","craftverse":"*"},"packages":[a,b]});
        Play::open(42, true, &selection.to_string()).unwrap()
    };
    let mut a = open(&base, &addon);
    let mut b = open(&addon, &base);
    assert_eq!(a.package_lock(), b.package_lock());
    assert_eq!(a.directory(), b.directory());
    assert_eq!(a.colors(), b.colors());
    assert!(a.bind_world("local:save:test"));
    let e = a.request_edit(0., -0.48, true, "bay:item:brick").unwrap();
    assert_eq!(a.commit_edit(&e), "ok");
    let key = a.take_regions().pop().unwrap();
    let record = a.region(&key).unwrap();
    assert!(!b.restore_region(&key, &record.replace("polished", "missing")));
    assert!(b.restore_region(&key, &record));
    assert!(b.restore_player(&a.player()));
    assert_eq!(record, b.region(&key).unwrap());
    let read = |p: &Play| {
        p.world
            .get(p.pick(0., -0.48).unwrap().block)
            .unwrap()
            .unwrap()
    };
    let (x, y) = (read(&a), read(&b));
    assert_ne!(x.id.index(), y.id.index());
    assert_eq!(x.state, y.state);
    assert_eq!(y.state.unwrap().brightness.level(), 6);
    assert_eq!(a.target(0., -0.48), b.target(0., -0.48));
}
