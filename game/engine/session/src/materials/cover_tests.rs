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

fn surface(p: &Play, at: Block) -> &Entry {
    let v = p.world.get(at).unwrap().unwrap();
    &p.materials.entries[v.id.index() as usize]
}

fn remove_cover(p: &mut Play, slot: &str) {
    p.input.advance();
    let event = p.request_edit(0., -0.68, false, slot).unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
}

#[test]
fn cover_states_follow_snow_on_all_three_surfaces() {
    let mut p = Play::new(42, true);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let base = Block([x + 2, y - 1, z]);
    let top = Block([x + 2, y, z]);
    for name in ["grass_block", "podzol", "mycelium"] {
        let id = format!("craftverse:block:{name}");
        let bare = p.materials.initial[id.as_str()];
        put(&mut p, base.0, Some(bare));
        let mut state = surface(&p, base).state.clone();
        assert_eq!(state.properties["snowy"], "false");
        state.properties.insert("snowy".into(), "true".into());
        let rows: Vec<TileBinding> = serde_json::from_value(json!([id, {"state":state}])).unwrap();
        let (_, faces) = p.bind_tile_models(&rows).unwrap();
        assert_eq!(faces[2], [3, 3, 4, 5, 3, 3]);
        for item in ["craftverse:item:snow", "craftverse:item:snow_block"] {
            let rev = p.world.revision(base.into()).unwrap();
            place(&mut p, -0.68, item);
            assert_eq!(p.world.revision(base.into()), Some(rev + 1));
            assert_eq!(surface(&p, base).state, state);
            assert_eq!(surface(&p, base).tile, 2);
            assert_ne!(surface(&p, base).rgb, p.materials.entries[bare].rgb);
            remove_cover(&mut p, "");
            assert!(p.world.get(top).unwrap().is_none());
            assert_eq!(surface(&p, base).tile, 1);
            assert_eq!(surface(&p, base).state.properties["snowy"], "false");
        }
        let powder = p.materials.initial["craftverse:block:powder_snow"];
        put(&mut p, top.0, Some(powder));
        assert_eq!(surface(&p, base).state, state);
        let stone = p.materials.initial["craftverse:block:stone"];
        put(&mut p, top.0, Some(stone));
        assert_eq!(surface(&p, base).state.properties["snowy"], "false");
        put(&mut p, top.0, None);
    }
    // The covering cell can be in another section and arrive before its support.
    let y = (y.div_euclid(SIDE) + 1) * SIDE;
    let base = Block([x, y - 1, z]);
    let top = Block([x, y, z]);
    let snow = p.materials.initial["craftverse:block:snow_block"];
    let soil = p.materials.initial["craftverse:block:podzol"];
    put(&mut p, top.0, Some(snow));
    put(&mut p, base.0, Some(soil));
    assert_eq!(surface(&p, base).state.properties["snowy"], "true");
    // Simulate an initial terrain/edited column with a stale cached appearance.
    let bare = p.voxel(soil);
    p.window
        .journal
        .get_mut(&base.into())
        .unwrap()
        .insert(base, Some(bare));
    let mut q = reload(&mut p, Play::new(42, true));
    assert_eq!(surface(&q, base).state.properties["snowy"], "true");
    let commit = q.world.edit([(top, None), (base, Some(bare))]).unwrap();
    assert_eq!(commit.changes.len(), 2);
    assert_eq!(surface(&q, base).state.properties["snowy"], "false");
}

#[test]
fn cover_states_work_in_addons_and_standalone_packs() {
    for (ns, name) in [("bay", "brick"), ("shoal", "salt_brick")] {
        let mut selection = brick_pack(ns == "bay", "cube", &[json!({})]);
        let files = &mut selection["packages"][0]["files"];
        let block = format!("{ns}:block:soil");
        let cover = format!("{ns}:block:{name}");
        files["data/blocks/soil.json"] = json!(
            json!({
                "id":block,"name":"Soil","definition":{
                    "model":"cube","collision":"full","queue":"opaque","color":[100,70,55],
                    "initial":{"frosted":"false"},
                    "states":[{"properties":{"frosted":"false"},"brightness":0},
                              {"properties":{"frosted":"true"},"brightness":0}]
                }
            })
            .to_string()
        );
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        let rule =
            json!({"block":block,"property":"frosted","covers":[cover],"color":[204,209,212]});
        let mut open = |rules: Value| {
            book["gathering"]["coverStates"] = rules;
            selection["packages"][0]["files"][path] = json!(book.to_string());
            Play::open(42, false, &selection.to_string())
        };
        assert!(open(json!([rule, rule])).is_none());
        for (key, value) in [
            ("property", json!("other")),
            ("covers", json!([])),
            ("covers", json!([cover, cover])),
            ("covers", json!([format!("{ns}:block:missing")])),
            ("block", json!("craftverse:block:podzol")),
        ] {
            let mut invalid = rule.clone();
            invalid[key] = value;
            assert!(open(json!([invalid])).is_none());
        }
        let mut p = open(json!([rule])).unwrap();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let at = Block([x + 2, y - 1, z]);
        let soil = p.materials.initial[block.as_str()];
        put(&mut p, at.0, Some(soil));
        p.items.backpack =
            serde_json::from_value(json!([{"item":format!("{ns}:item:{name}"),"count":1}]))
                .unwrap();
        place(&mut p, -0.68, "0");
        assert_eq!(surface(&p, at).state.properties["frosted"], "true");
        let mut q = reload(&mut p, open(json!([rule])).unwrap());
        assert_eq!(surface(&q, at).state.properties["frosted"], "true");
        assert!(q.bind_world(WORLD));
        remove_cover(&mut q, "0");
        assert_eq!(surface(&q, at).state.properties["frosted"], "false");
    }
}

#[test]
fn snow_layers_and_copper_finishes_survive_a_checkpoint() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let base = Block([x + 2, y - 1, z]);
    let top = Block([x + 2, y, z]);
    let grass = p.materials.initial["craftverse:block:grass_block"];
    put(&mut p, base.0, Some(grass));
    p.items.backpack = serde_json::from_value(json!([
       {"item":"craftverse:item:snow","count":8},
       {"item":"craftverse:item:spade","count":1,"durability":24},
       {"item":"craftverse:item:honeycomb","count":1},
       {"item":"craftverse:item:wooden_axe","count":1,"durability":12}
    ]))
    .unwrap();
    for n in 1..=8 {
        place(&mut p, (-(1.62 - (n - 1) as f32 / 8.) / 2.).atan(), "0");
        let entry = surface(&p, top);
        assert_eq!(entry.state.properties["layers"], n.to_string());
        assert_eq!(surface(&p, base).state.properties["snowy"], "true");
        let Shape::Boxes(parts) = entry.geometry else {
            panic!()
        };
        assert_eq!(parts.boxes()[0][4], n * 2);
    }
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(WORLD));
    for i in 1..=6 {
        q.input.advance();
        let e = q.request_edit(0., -0.31, false, "1").unwrap();
        assert_eq!(q.commit_edit(&e), if i == 6 { "ok" } else { "working" });
    }
    let drop = &q.sim.drops[&q.instance][0].stack;
    assert_eq!(drop.item.name(), "snowball");
    assert_eq!(drop.count.get(), 8);
    assert_eq!(surface(&q, base).state.properties["snowy"], "false");
    let copper = q.materials.initial["craftverse:block:exposed_copper"];
    put(&mut q, base.0, Some(copper));
    for (slot, name) in [
        (2, "waxed_exposed_copper"),
        (3, "exposed_copper"),
        (3, "copper_block"),
    ] {
        q.input.advance();
        assert_eq!(
            q.command(
                q.epoch(),
                &json!({"verb":"use","slot":slot,"yaw":0,"pitch":-0.68}).to_string()
            ),
            "ok"
        );
        assert_eq!(q.block_name(base.0).unwrap().name(), name);
    }
    assert!(q.items.backpack[2].is_none());
    assert_eq!(q.items.backpack[3].as_ref().unwrap().durability, Some(10));
}

#[test]
fn material_wax_requires_compatible_owned_targets_and_survives_reload() {
    for (ns, name) in [("bay", "brick"), ("shoal", "salt_brick")] {
        let mut selection = brick_pack(ns == "bay", "cube", &[json!({})]);
        let files = &mut selection["packages"][0]["files"];
        let source = format!("{ns}:block:plain");
        let finished = format!("{ns}:block:sealed");
        let item = format!("{ns}:item:{name}");
        let mut block: Value =
            serde_json::from_str(files[format!("data/blocks/{name}.json")].as_str().unwrap())
                .unwrap();
        block["id"] = json!(source);
        files["data/blocks/plain.json"] = json!(block.to_string());
        block["id"] = json!(finished);
        files["data/blocks/sealed.json"] = json!(block.to_string());
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        let mut open = |target: &str| {
            book["gathering"]["reactions"] = json!([{"block":source,"waxed":target,"wax":item}]);
            selection["packages"][0]["files"][path] = json!(book.to_string());
            Play::open(42, false, &selection.to_string())
        };
        assert!(open("craftverse:block:stone").is_none());
        assert!(open(&format!("{ns}:block:missing")).is_none());
        let mut p = open(&finished).expect(ns);
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let at = [x + 2, y - 1, z];
        let i = p.materials.initial[source.as_str()];
        put(&mut p, at, Some(i));
        p.items.backpack = serde_json::from_value(json!([{"item":item,"count":1}])).unwrap();
        p.input.advance();
        assert_eq!(
            p.command(
                p.epoch(),
                r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.68}"#
            ),
            "ok"
        );
        let q = reload(&mut p, open(&finished).unwrap());
        assert_eq!(q.block_name(at).unwrap().as_str(), finished);
        assert!(q.items.backpack[0].is_none());
    }
}
