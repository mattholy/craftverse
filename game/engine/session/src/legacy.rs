//! Captured from the browser before pack-based play. Never derive the input from today's writer.
use super::*;
use serde_json::{Value, json};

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
    let mut p = Play::new(42, true);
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
    assert!(!p.restore_region(key, &upgraded.replace("home", "other")));
    assert!(p.restore_region(key, &upgraded));
    assert_eq!(p.region(key), Some(upgraded));
    assert!(p.restore_player(player["body"].as_str().unwrap()));
    assert_eq!(p.target(0., -0.48), [-2037., 100., -1016., -1., 0., 0.]);
    let items = json!({"backpack":player["backpack"],"workshop":player["workshop"]});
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
        json!({"item":"craftverse:brick","count":1})
    );
    assert_eq!(
        after["workshop"]["kiln"]["slots"],
        json!([{"item":"craftverse:soil","count":7},null])
    );
}

#[test]
fn v12_seed_42_preserves_landmarks_and_open_space() {
    let p = Play::new(42, true);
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
            cell.map(|v| p.materials.entries[v.id.index() as usize]
                .state
                .id
                .as_str()
                .split_once(':')
                .unwrap()
                .1),
            expected,
            "{xyz:?}"
        );
    }
}
