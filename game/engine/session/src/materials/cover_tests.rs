use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload, tick};
use serde_json::{Value, json};

const WORLD: &str = "local:save:cover";

fn place(p: &mut Play, pitch: f32, slot: &str) {
    p.input.advance();
    let event = p.request_edit(0., pitch, true, slot).unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    assert_eq!(p.commit_edit(&event), "stale");
}

#[test]
fn shovel_paths_revert_only_under_a_solid_cover() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let base = [x + 2, y - 1, z];
    let above = [x + 2, y, z];
    p.items.backpack = serde_json::from_value(json!([
        {"item":"craftverse:item:spade","count":1,"durability":6},
        {"item":"craftverse:item:oak_slab","count":2},
        {"item":"craftverse:item:stone","count":1}
    ]))
    .unwrap();
    let use_spade = r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.68}"#;
    for name in [
        "grass_block",
        "coarse_dirt",
        "rooted_dirt",
        "podzol",
        "mycelium",
        "dirt",
    ] {
        let soil = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        put(&mut p, base, Some(soil));
        p.input.advance();
        assert_eq!(p.command(p.epoch(), use_spade), "ok", "{name}");
        assert_eq!(p.block_name(base).unwrap().name(), "dirt_path");
    }
    assert!(p.items.backpack[0].is_none());
    assert!(p.sim.drops.is_empty());
    // An obstructed placement cannot raise the ground or spend the stone.
    let path = p.materials.initial["craftverse:block:dirt_path"];
    let feet = [x, y - 1, z];
    put(&mut p, feet, Some(path));
    p.input.advance();
    let event = p.request_edit(0., -1.56, true, "2").unwrap();
    assert_eq!(p.commit_edit(&event), "rejected");
    assert_eq!(p.block_name(feet).unwrap().name(), "dirt_path");
    let field = p.materials.initial["craftverse:block:farmland"];
    put(&mut p, base, Some(field));
    place(&mut p, -0.68, "2");
    assert_eq!(p.block_name(base).unwrap().name(), "dirt");
    assert!(p.items.backpack[2].is_none());
    put(&mut p, above, None);
    put(&mut p, base, Some(path));
    place(&mut p, -0.68, "1");
    assert_eq!(p.block_name(base).unwrap().name(), "dirt_path");
    place(&mut p, -0.51, "1");
    assert_eq!(p.block_name(base).unwrap().name(), "dirt");
    assert!(p.items.backpack[1].is_none());
    let sand = p.materials.initial["craftverse:block:sand"];
    let landing = [x + 3, y - 1, z];
    put(&mut p, landing, Some(path));
    put(&mut p, [x + 3, y + 3, z], Some(sand));
    tick(&mut p, 120);
    let q = reload(&mut p, Play::new(42, false));
    assert_eq!(q.block_name(base).unwrap().name(), "dirt");
    assert_eq!(q.block_name(above).unwrap().name(), "oak_slab");
    assert_eq!(q.block_name(landing).unwrap().name(), "dirt");
    assert_eq!(q.block_name([x + 3, y, z]).unwrap().name(), "sand");
    assert!(q.sim.drops.is_empty());
}

#[test]
fn covered_surfaces_are_pack_owned_and_persist_with_their_cover() {
    for (ns, item) in [("bay", "brick"), ("shoal", "salt_brick")] {
        let mut selection = brick_pack(ns == "bay", "cube", &[json!({})]);
        let files = &mut selection["packages"][0]["files"];
        let surface = format!("{ns}:block:track");
        let result = format!("{ns}:block:packed");
        for (name, id, model) in [("track", &surface, "elements"), ("packed", &result, "cube")] {
            let mut tile = json!({"id":id,"name":"Tile","definition":{
                "model":model,"collision":"full","queue":"opaque","color":[90,80,70],
                "initial":{},"states":[{"properties":{},"brightness":0}]}});
            if model == "elements" {
                tile["definition"]["elements"] = json!([[0, 0, 0, 16, 14, 16]]);
            }
            files[format!("data/blocks/{name}.json")] = json!(tile.to_string());
        }
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        let rule = json!({"block":surface,"result":result});
        let mut open = |rules: Value| {
            book["gathering"]["covered"] = rules;
            selection["packages"][0]["files"][path] = json!(book.to_string());
            Play::open(42, false, &selection.to_string())
        };
        assert!(open(json!([rule, rule])).is_none());
        assert!(open(json!([{"block":surface,"result":"craftverse:block:dirt"}])).is_none());
        let mut p = open(json!([rule])).unwrap();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let at = [x + 2, y - 1, z];
        let index = p.materials.initial[surface.as_str()];
        put(&mut p, at, Some(index));
        p.items.backpack =
            serde_json::from_value(json!([{"item":format!("{ns}:item:{item}"),"count":1}]))
                .unwrap();
        place(&mut p, -0.68, "0");
        let q = reload(&mut p, open(json!([rule])).unwrap());
        assert_eq!(q.block_name(at).unwrap().as_str(), result);
        assert_eq!(q.block_name([x + 2, y, z]).unwrap().name(), item);
        assert!(q.items.backpack[0].is_none());
    }
}
