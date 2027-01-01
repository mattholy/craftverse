use super::model_tests::{platform, slab_pack};
use super::*;
use crate::flow::tests::{put, reload};
use serde_json::{Value, json};

const WORLD: &str = "local:save:slabs";

fn edit(p: &mut Play, pitch: f32, place: bool, slot: &str) -> String {
    p.input.advance();
    let event = p.request_edit(0., pitch, place, slot).unwrap();
    let result = p.commit_edit(&event);
    assert_eq!(p.commit_edit(&event), "stale");
    result
}

fn check(p: &Play, at: Block, shape: Shape) {
    let v = p.world.get(at).unwrap().unwrap();
    assert_eq!(p.shapes.shape(v), shape);
    assert_eq!(v.opaque, shape == Shape::Full);
}

#[cfg(test)]
fn recover(p: &mut Play, at: Block, pitch: f32, id: &str, count: u16) {
    let tool = if id.ends_with("snow_brick_slab") {
        "spade"
    } else {
        "pick"
    };
    p.items.backpack[1] = serde_json::from_value(json!({
        "item":format!("craftverse:item:{tool}"), "count":1, "durability":1
    }))
    .unwrap();
    assert_eq!(p.pick(0., pitch).unwrap().block, at);
    for step in 1..=180 {
        let result = edit(p, pitch, false, "1");
        if result == "ok" {
            break;
        }
        assert_eq!(result, "working", "{id} step {step}");
        assert!(p.sim.drops.is_empty());
    }
    assert!(p.world.get(at).unwrap().is_none(), "{id}");
    assert!(p.items.backpack[1].is_none());
    let drops = p.sim.drops.remove(&p.instance).unwrap();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].at, at.0);
    assert_eq!(drops[0].stack.item.as_str(), id);
    assert_eq!(drops[0].stack.count.get(), count);
}

#[test]
fn every_slab_places_against_floor_and_ceiling_combines_and_breaks_once() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let floor = Block([x + 2, y, z]);
    let upper = Block([x + 2, y + 1, z]);
    let ceiling = p.voxel(p.materials.initial[&p.game.layers.base]);
    p.world
        .set(Block([x + 2, y + 2, z]), Some(ceiling))
        .unwrap();
    let eye = p.actor.eye_height;
    let ids = p
        .materials
        .build
        .iter()
        .filter(|(id, _)| id.name().ends_with("_slab"))
        .map(|(id, _)| id.as_str().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 106);
    for id in ids {
        p.items.backpack = serde_json::from_value(json!([{"item":id,"count":6}])).unwrap();
        for (at, pitch, shape, inner, height) in [
            (floor, -0.68, Shape::LowerSlab, -0.51, eye),
            (upper, 0.18, Shape::UpperSlab, 0.12, UNIT * 5 / 4),
        ] {
            for count in [1, 2] {
                p.actor.eye_height = eye;
                assert_eq!(edit(&mut p, pitch, true, "0"), "ok", "{id}");
                check(&p, at, shape);
                p.actor.eye_height = height;
                assert_eq!(p.pick(0., inner).unwrap().block, at);
                if count == 2 {
                    assert_eq!(edit(&mut p, inner, true, "0"), "ok");
                    check(&p, at, Shape::Full);
                }
                recover(&mut p, at, inner, &id, count);
            }
        }
        assert!(p.items.backpack.iter().all(Option::is_none));
    }
}

#[test]
fn side_height_and_gap_placement_respect_material_body_and_permissions() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let wall = p.voxel(p.materials.initial[&p.game.layers.base]);
    p.world.set(Block([x + 2, y + 1, z]), Some(wall)).unwrap();
    p.items.backpack = serde_json::from_value(json!([
        {"item":"craftverse:item:oak_slab","count":4},
        {"item":"craftverse:item:stone_slab","count":1}
    ]))
    .unwrap();
    let at = Block([x + 1, y + 1, z]);
    assert_eq!(edit(&mut p, -0.2, true, "0"), "ok");
    check(&p, at, Shape::LowerSlab);
    assert_eq!(p.pick(0., 0.).unwrap().block, Block([x + 2, y + 1, z]));
    assert_eq!(edit(&mut p, 0., true, "1"), "rejected");
    assert_eq!(p.items.backpack[1].as_ref().unwrap().count.get(), 1);
    p.set_permissions(Permissions {
        place: false,
        ..Permissions::LOCAL
    });
    assert!(p.request_edit(0., 0., true, "0").is_none());
    p.set_permissions(Permissions::LOCAL);
    assert_eq!(edit(&mut p, 0., true, "0"), "ok");
    check(&p, at, Shape::Full);
    // A third slab against the side would intersect the player.
    assert_eq!(edit(&mut p, 0., true, "0"), "rejected");
    assert_eq!(p.items.backpack[0].as_ref().unwrap().count.get(), 2);
    p.world.set(at, None).unwrap();
    assert_eq!(edit(&mut p, 0., true, "0"), "ok");
    check(&p, at, Shape::UpperSlab);
}

// Replace only the package data. The independent world pays three pieces
// for a pair so a hard-coded doubling rule cannot pass this check.
#[cfg(test)]
fn slab_selection(addon: bool, condition: Value, table: &str) -> Value {
    let mut selection = slab_pack();
    selection["packages"].as_array_mut().unwrap().truncate(1);
    selection["roots"] = json!({"shoal":"*"});
    let (namespace, name, count) = if addon {
        let pack = craftverse_content::official_package("official");
        let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
        let mut block: Value = serde_json::from_str(
            selection["packages"][0]["files"]["data/blocks/salt_brick.json"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        block["id"] = json!("bay:block:brick");
        let mut book: Value = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/packs/bay/data/workshop.json"
        ))
        .unwrap();
        book["items"][0]["places"]["properties"] = json!({"type":"bottom"});
        book["gathering"] = json!({"tables":[],"harvest":[]});
        selection = json!({
            "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[{
                "manifest": include_str!("../../../../../tests/fixtures/packs/bay/manifest.json"),
                "digest":"bay-slabs","files":{"data/blocks/brick.json":block.to_string(),"data/workshop.json":book.to_string()}
            },{
                "manifest":pack.manifest,"digest":pack.digest,"files":files,
                "game":include_str!("../../../../content/game.json")
            }]
        });
        ("bay", "brick", 2)
    } else {
        ("shoal", "salt_brick", 3)
    };
    let bytes = &mut selection["packages"][0]["files"]["data/workshop.json"];
    let mut book: Value = serde_json::from_str(bytes.as_str().unwrap()).unwrap();
    let block = format!("{namespace}:block:{name}");
    let g = &mut book["gathering"];
    let rules = g["harvest"].as_array_mut().unwrap();
    rules.retain(|r| r["block"] != block);
    rules.push(json!({"block":block,"ticks":1,"worldDrop":true,"table":format!("{namespace}:loot_table:single"),
        "stateTable":{"when":condition,"table":table}}));
    for (label, n) in [("single", 1), ("pair", count)] {
        g["tables"].as_array_mut().unwrap().push(json!({
            "id":format!("{namespace}:loot_table:{label}"),
            "drops":[{"stack":{"item":format!("{namespace}:item:{name}"),"count":n}}]
        }));
    }
    *bytes = json!(book.to_string());
    selection
}

#[test]
fn addon_and_independent_root_harvest_the_saved_state_in_their_own_namespace() {
    for (addon, id, table, n) in [
        (true, "bay:item:brick", "bay:loot_table:pair", 2),
        (false, "shoal:item:salt_brick", "shoal:loot_table:pair", 3),
    ] {
        let selection = slab_selection(addon, json!({"type":"double"}), table);
        let open = || Play::open(42, false, &selection.to_string()).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let pos = Block([x + 2, y, z]);
        p.items.backpack = serde_json::from_value(json!([{"item":id,"count":2}])).unwrap();
        assert_eq!(edit(&mut p, -0.68, true, "0"), "ok");
        assert_eq!(edit(&mut p, -0.51, true, "0"), "ok");
        let mut q = reload(&mut p, open());
        assert!(q.bind_world(WORLD));
        assert_eq!(q.pick(0., -0.51).unwrap().block, pos);
        assert_eq!(edit(&mut q, -0.51, false, "0"), "ok");
        assert!(q.items.backpack.iter().all(Option::is_none));
        let drops = &q.sim.drops[&q.instance];
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].stack.item.as_str(), id);
        assert_eq!(drops[0].stack.count.get(), n);
        if addon {
            let mut missing = ecology::tests::selection();
            missing["roots"]["bay"] = json!("*");
            missing["packages"]
                .as_array_mut()
                .unwrap()
                .push(selection["packages"][0].clone());
            assert!(Play::open(42, false, &missing.to_string()).is_none());
        }
    }
}

#[test]
fn invalid_state_loot_is_rejected_before_play() {
    for (condition, table) in [
        (json!({}), "shoal:loot_table:pair"),
        (json!({"type":"triple"}), "shoal:loot_table:pair"),
        (
            json!({"type":"double","foo":"bar"}),
            "shoal:loot_table:pair",
        ),
        (json!({"type":"double"}), "shoal:loot_table:missing"),
        (json!({"type":"double"}), "bay:loot_table:pair"),
    ] {
        let selection = slab_selection(false, condition, table);
        assert!(Play::open(42, false, &selection.to_string()).is_none());
    }
}

#[test]
fn adjacent_slab_change_across_a_chunk_boundary_invalidates_the_intent() {
    use craftverse_engine::coords::SIDE;
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let boundary = (x.div_euclid(SIDE) + 1) * SIDE;
    let at = Block([boundary - 1, y + 1, z]);
    let wall = Block([boundary, y + 1, z]);
    p.actor.body = p.game.actor.body(Block([boundary - 2, y, z])).unwrap();
    p.world
        .set(
            wall,
            Some(p.voxel(p.materials.initial[&p.game.layers.base])),
        )
        .unwrap();
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:oak_slab","count":2}])).unwrap();
    assert_eq!(edit(&mut p, -0.2, true, "0"), "ok");
    check(&p, at, Shape::LowerSlab);
    p.input.advance();
    let event = p.request_edit(0., 0., true, "0").unwrap();
    assert_eq!(p.pick(0., 0.).unwrap().block, wall);
    p.world.set(at, None).unwrap();
    assert_eq!(p.pick(0., 0.).unwrap().block, wall);
    assert_eq!(p.commit_edit(&event), "stale");
    assert_eq!(p.items.backpack[0].as_ref().unwrap().count.get(), 1);
    assert!(p.world.get(at).unwrap().is_none());
}

#[test]
fn full_drop_queue_preserves_both_halves_and_last_tool_use() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let at = Block([x + 2, y, z]);
    p.items.backpack = serde_json::from_value(json!([
        {"item":"craftverse:item:stone_slab","count":2},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":1}
    ]))
    .unwrap();
    let mut drops = vec![p.items.backpack[0].clone(); 256];
    assert_eq!(edit(&mut p, -0.68, true, "0"), "ok");
    assert_eq!(edit(&mut p, -0.51, true, "0"), "ok");
    for _ in 1..90 {
        assert_eq!(edit(&mut p, -0.51, false, "1"), "working");
    }
    assert!(p.sim.return_drops(&p.instance, at, drops.iter_mut(), true));
    assert_eq!(edit(&mut p, -0.51, false, "1"), "full");
    check(&p, at, Shape::Full);
    assert_eq!(p.sim.drops[&p.instance].len(), 256);
    assert_eq!(p.items.backpack[1].as_ref().unwrap().durability, Some(1));
}

#[test]
fn all_slab_layers_round_trip_across_chunk_boundaries() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let states = p
        .materials
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.state.id.name().ends_with("_slab"))
        .map(|(i, entry)| (i, entry.state.clone()))
        .collect::<Vec<_>>();
    assert_eq!(states.len(), 318);
    let positions = states
        .iter()
        .enumerate()
        .map(|(n, (i, state))| {
            let n = n as i64;
            let at = [x - 9 + n % 18, y + 4, z - 9 + n / 18];
            put(&mut p, at, Some(*i));
            (Block(at), state)
        })
        .collect::<Vec<_>>();
    let q = reload(&mut p, Play::new(42, false));
    for (at, state) in positions {
        let v = q.world.get(at).unwrap().unwrap();
        assert_eq!(&q.materials.entries[v.id.index() as usize].state, state);
        assert_eq!(v.opaque, state.properties["type"] == "double");
    }
}
