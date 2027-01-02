//! Survival processing through the same aim, inventory and checkpoint paths as play.
use super::*;
use flow::tests::{put, reload, tick};
use serde_json::{Value, json};
use std::f32::consts::PI;
use table_pack_tests::{click, count, panel};

const WORLD: &str = "local:save:smelting";
const PITCH: f32 = -0.48;

fn prepare(p: &mut Play, stacks: Value) {
    assert!(p.bind_world(WORLD));
    p.items.backpack = serde_json::from_value(stacks).unwrap();
    // Use the same level work area over both generators.
    let [x, floor, z] = p.spawn_point.0;
    let y = floor + 8;
    p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
    let support = p.materials.initial[&p.game.layers.base];
    for dx in -3..=3 {
        put(p, [x + dx, y - 1, z], Some(support));
    }
}

fn place(p: &mut Play, yaw: f32) -> Block {
    let event = p.request_edit(yaw, PITCH, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    p.step(0., 0., 0., false, false, false);
    p.pick(yaw, PITCH).unwrap().block
}

fn open(p: &mut Play, yaw: f32) -> Value {
    let request = json!({"verb":"use","yaw":yaw,"pitch":PITCH,"slot":0});
    assert_eq!(p.command(p.epoch(), &request.to_string()), "ok");
    let view = panel(p);
    assert_eq!(view["kind"], "processing");
    assert!(view["revision"].is_u64());
    view
}

fn apply(p: &mut Play, view: &Value, action: Value) -> String {
    let request = json!({"table":{"revision":view["revision"],"action":action}});
    p.command(p.epoch(), &request.to_string())
}

fn load(p: &mut Play) {
    for (from, to) in [(1, 0), (2, 1)] {
        click(p, "backpack", from, false);
        click(p, "grid", to, false);
    }
}

#[cfg(test)]
fn official(input: u16, fuel: u16) -> (Play, Block) {
    supplied(Play::new(42, false), input, fuel)
}

#[cfg(test)]
fn supplied(mut p: Play, input: u16, fuel: u16) -> (Play, Block) {
    prepare(
        &mut p,
        json!([
            {"item":"craftverse:item:furnace","count":2},
            {"item":"craftverse:item:cobblestone","count":input},
            {"item":"craftverse:item:oak_planks","count":fuel},
            {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":47},
            {"item":"craftverse:item:sand","count":1}
        ]),
    );
    let at = place(&mut p, 0.);
    (p, at)
}

fn check_light(p: &Play, at: Block, lit: bool) {
    let voxel = p.world.get(at).unwrap().unwrap();
    let state = &p.materials.entries[voxel.id.index() as usize].state;
    assert_eq!(state.properties["lit"], lit.to_string());
    let surface = voxel.state.unwrap();
    assert_eq!(surface.facing, Facing::West);
    assert_eq!(surface.brightness.level(), if lit { 13 } else { 0 });
    assert_eq!(p.port_at(at).unwrap().facing, 2);
}

#[test]
fn independent_furnaces_keep_facing_and_paid_fuel_through_a_checkpoint() {
    let (mut p, at) = official(1, 2);
    let other = place(&mut p, PI);
    assert_ne!(at, other);
    open(&mut p, PI);
    click(&mut p, "backpack", 2, true);
    click(&mut p, "grid", 1, false);
    let waiting = panel(&mut p);
    assert_eq!(waiting["slots"][1]["count"], 1);
    assert_eq!(open(&mut p, 0.)["slots"], json!([null, null]));
    check_light(&p, at, false);
    load(&mut p);
    let cold = panel(&mut p);
    tick(&mut p, 1);
    check_light(&p, at, true);
    assert_eq!(
        apply(&mut p, &cold, json!({"quick":["grid",1]})),
        "rejected"
    );
    let firing = panel(&mut p);
    assert!(firing["slots"][1].is_null());
    assert_eq!(firing["fuel"], 100);
    let machine = p.port_at(at).unwrap().process.as_ref().unwrap();
    assert_eq!(
        (machine.elapsed, machine.remaining, machine.duration),
        (1, 899, 900)
    );
    assert_ne!(firing["revision"], cold["revision"]);
    tick(&mut p, 299);
    let half = panel(&mut p);
    assert_eq!(half["progress"], 50);
    assert!(half["output"].is_null());
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(WORLD));
    assert!(panel(&mut q).is_null());
    check_light(&q, at, true);
    let resumed = open(&mut q, 0.);
    for key in ["slots", "progress", "fuel", "output"] {
        assert_eq!(resumed[key], half[key]);
    }
    tick(&mut q, 299);
    assert!(panel(&mut q)["output"].is_null());
    tick(&mut q, 1);
    let done = panel(&mut q);
    assert_eq!(
        done["output"],
        json!({"item":"craftverse:item:stone","count":1})
    );
    assert_eq!(done["slots"], json!([null, null]));
    assert_eq!(done["progress"], 0);
    let take = json!({"quick":["output",0]});
    assert_eq!(apply(&mut q, &done, take.clone()), "ok");
    assert_eq!(apply(&mut q, &done, take), "rejected");
    assert_eq!(count(&q, "craftverse:item:stone"), 1);
    tick(&mut q, 299);
    check_light(&q, at, true);
    tick(&mut q, 1);
    check_light(&q, at, false);
    assert_eq!(panel(&mut q)["fuel"], 0);
    let idle = open(&mut q, PI);
    assert_eq!(idle["slots"], waiting["slots"]);
    assert_eq!(idle["fuel"], 0);
    assert!(idle["output"].is_null());
}

#[test]
fn replacing_the_input_restarts_work_and_an_incompatible_output_blocks_ignition() {
    let (mut p, _) = official(1, 2);
    open(&mut p, 0.);
    click(&mut p, "backpack", 1, false);
    let held = panel(&mut p);
    for action in [
        json!({"click":{"slot":["grid",1],"right":false}}),
        json!({"click":{"slot":["output",0],"right":false}}),
        json!({"quick":["grid",2]}),
        json!("craft"),
    ] {
        assert_eq!(apply(&mut p, &held, action), "rejected");
        assert_eq!(panel(&mut p), held);
    }
    click(&mut p, "grid", 0, false);
    let ready = panel(&mut p);
    assert_eq!(apply(&mut p, &ready, json!({"quick":["backpack",2]})), "ok");
    tick(&mut p, 120);
    assert_eq!(panel(&mut p)["progress"], 20);
    let swap = json!({"hotbar":{"from":["grid",0],"index":4}});
    let partial = panel(&mut p);
    assert_eq!(apply(&mut p, &partial, swap), "ok");
    assert_eq!(panel(&mut p)["progress"], 0);
    tick(&mut p, 600);
    assert_eq!(panel(&mut p)["output"]["item"], "craftverse:item:glass");
    click(&mut p, "backpack", 4, false);
    click(&mut p, "grid", 0, false);
    tick(&mut p, 600);
    let blocked = panel(&mut p);
    assert_eq!(blocked["slots"][0], ready["slots"][0]);
    assert_eq!(
        blocked["slots"][1],
        json!({"item":"craftverse:item:oak_planks","count":1})
    );
    assert_eq!(blocked["fuel"], 0);
    assert_eq!(blocked["progress"], 0);
    let take = json!({"hotbar":{"from":["output",0],"index":4}});
    assert_eq!(apply(&mut p, &blocked, take), "ok");
    assert_eq!(panel(&mut p)["backpack"][4], blocked["output"]);
    tick(&mut p, 600);
    assert_eq!(panel(&mut p)["output"]["item"], "craftverse:item:stone");
}

fn ready_to_break() -> (Play, Block, Value) {
    let (mut p, at) = official(2, 2);
    open(&mut p, 0.);
    load(&mut p);
    tick(&mut p, 600);
    let before = panel(&mut p);
    for _ in 1..159 {
        p.step(0., 0., 0., false, false, false);
        let dig = p.request_edit(0., PITCH, false, "3").unwrap();
        assert_eq!(p.commit_edit(&dig), "working");
    }
    p.step(0., 0., 0., false, false, false);
    check_light(&p, at, true);
    (p, at, before)
}

#[test]
fn a_lit_furnace_keeps_all_contents_wear_and_experience_when_drops_would_overflow() {
    let (mut p, at, _) = ready_to_break();
    // Three free entries would fit the contents alone, not the furnace too.
    let mut filler = vec![p.items.backpack[0].clone(); 253];
    assert!(p.sim.return_drops(&p.instance, at, filler.iter_mut(), true));
    let dig = p.request_edit(0., PITCH, false, "3").unwrap();
    let before = (p.items(), p.region("simulation").unwrap());
    assert_eq!(p.commit_edit(&dig), "full");
    assert_eq!((p.items(), p.region("simulation").unwrap()), before);
    check_light(&p, at, true);
}

#[test]
fn mining_a_lit_furnace_releases_each_slot_once_without_refunding_spent_fuel() {
    let (mut p, at, before) = ready_to_break();
    let dig = p.request_edit(0., PITCH, false, "3").unwrap();
    assert_eq!(p.commit_edit(&dig), "ok");
    assert_eq!(p.commit_edit(&dig), "stale");
    assert!(p.block_name(at.0).is_none() && p.port_at(at).is_none());
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 4);
    for stack in [
        &before["slots"][0],
        &before["slots"][1],
        &before["output"],
        &before["backpack"][0],
    ] {
        assert_eq!(stack["count"], 1);
        assert!(
            drops
                .iter()
                .any(|d| serde_json::to_value(&d.stack).unwrap() == *stack)
        );
    }
}

fn exercise_package(mut selection: Value, ns: &str, name: &str, input: &str, fuel: &str) {
    let block = format!("{ns}:block:{name}");
    let product = format!("{ns}:item:{name}");
    let station = format!("{ns}:station:kiln");
    let file = &mut selection["packages"][0]["files"]["data/workshop.json"];
    let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
    book["blockUses"] = json!([{"block":block,"kind":"processing","station":station}]);
    for (key, entry) in [
        (
            "stations",
            json!({"id":station,"slots":[64,64],"output":64,
            "fuels":[{"item":fuel,"ticks":14}]}),
        ),
        (
            "processes",
            json!({"id":format!("{ns}:process:fire"),"station":station,
            "inputs":[{"item":input,"count":1}],"output":{"item":product,"count":1},
            "ticks":8,"experienceHundredths":100}),
        ),
    ] {
        book.as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert(json!([]))
            .as_array_mut()
            .unwrap()
            .push(entry);
    }
    *file = json!(book.to_string());
    let selection = selection.to_string();
    let start = || Play::open(42, false, &selection).unwrap();
    let mut p = start();
    prepare(
        &mut p,
        json!([
            {"item":product,"count":1},{"item":input,"count":1},{"item":fuel,"count":1}
        ]),
    );
    place(&mut p, 0.);
    assert_eq!(open(&mut p, 0.)["block"], block);
    load(&mut p);
    tick(&mut p, 7);
    assert!(panel(&mut p)["output"].is_null());
    tick(&mut p, 1);
    let ready = panel(&mut p);
    assert_eq!(ready["output"], json!({"item":product,"count":1}));
    assert_eq!(ready["slots"], json!([null, null]));
    let xp = |p: &Play| p.items.workshop.life.as_ref().unwrap().xp;
    assert_eq!(xp(&p), 0);
    let mut q = reload(&mut p, start());
    assert!(q.bind_world(WORLD));
    let take = json!({"click":{"slot":["output",0],"right":false}});
    assert_eq!(apply(&mut q, &ready, take.clone()), "rejected");
    let restored = open(&mut q, 0.);
    assert_eq!(restored["output"], ready["output"]);
    assert_eq!(restored["fuel"], ready["fuel"]);
    assert_eq!(xp(&q), 0);
    q.set_permissions(Permissions {
        use_items: false,
        ..Permissions::LOCAL
    });
    assert_eq!(apply(&mut q, &restored, take.clone()), "rejected");
    q.set_permissions(Permissions::LOCAL);
    let current = open(&mut q, 0.);
    assert_eq!(apply(&mut q, &restored, take.clone()), "rejected");
    assert_eq!(apply(&mut q, &current, take.clone()), "ok");
    assert_eq!(apply(&mut q, &current, take), "rejected");
    assert_eq!(panel(&mut q)["cursor"], ready["output"]);
    assert_eq!(xp(&q), 1);
    click(&mut q, "backpack", 0, false);
    tick(&mut q, 6);
    assert_eq!(panel(&mut q)["fuel"], 0);
    assert_eq!(count(&q, &product), 1);
    assert_eq!(xp(&q), 1);
}

#[cfg(test)]
fn official_package() -> Value {
    let pack = craftverse_content::official_package("official-kiln");
    let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
    json!({"manifest":pack.manifest,"digest":pack.digest,"files":files,
        "game":include_str!("../../../content/game.json")})
}

#[test]
fn a_lit_property_requires_complete_boolean_pairs_and_cold_placement() {
    let mut selection = json!({
        "root":"craftverse","roots":{"craftverse":"*"},"packages":[official_package()]
    });
    let path = "data/blocks/furnace.json";
    let source = &selection["packages"][0]["files"][path];
    let block: Value = serde_json::from_str(source.as_str().unwrap()).unwrap();
    let valid = |s: &Value| Play::open(42, false, &s.to_string()).is_some();
    assert!(valid(&selection));
    for case in ["missing", "non_boolean", "hot_initial"] {
        let mut broken = block.clone();
        let states = broken["definition"]["states"].as_array_mut().unwrap();
        match case {
            "missing" => states.retain(|s| s["properties"]["lit"] == "false"),
            "non_boolean" => {
                for s in states {
                    if s["properties"]["lit"] == "true" {
                        s["properties"]["lit"] = json!("on");
                    }
                }
            }
            _ => broken["definition"]["initial"]["lit"] = json!("true"),
        }
        selection["packages"][0]["files"][path] = json!(broken.to_string());
        assert!(!valid(&selection), "{case}");
    }
    let files = &mut selection["packages"][0]["files"];
    files[path] = json!(block.to_string());
    let workshop = &mut files["data/workshop.json"];
    let mut book: Value = serde_json::from_str(workshop.as_str().unwrap()).unwrap();
    let item = book["items"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|i| i["id"] == "craftverse:item:furnace")
        .unwrap();
    item["places"]["properties"]["lit"] = json!("true");
    *workshop = json!(book.to_string());
    assert!(!valid(&selection));
}

#[test]
fn addon_uses_its_own_station_alongside_the_base_furnace() {
    let addon = json!({
        "manifest":include_str!("../../../../tests/fixtures/packs/bay/manifest.json"),
        "digest":"bay-kiln","files":{
            "data/blocks/brick.json":include_str!("../../../../tests/fixtures/packs/bay/data/blocks/brick.json"),
            "data/workshop.json":include_str!("../../../../tests/fixtures/packs/bay/data/workshop.json")
        }
    });
    let selection = json!({
        "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[addon,official_package()]
    });
    exercise_package(
        selection,
        "bay",
        "brick",
        "craftverse:item:stone",
        "craftverse:item:dirt",
    );
}

#[test]
fn standalone_station_runs_without_any_circuit_or_climate_system() {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let root = &mut selection["packages"][0];
    root["digest"] = json!("shoal-kiln");
    let mut game: Value = serde_json::from_str(root["game"].as_str().unwrap()).unwrap();
    for field in [
        "circuit", "climate", "fluid", "fire", "crop", "fauna", "combat",
    ] {
        game.as_object_mut().unwrap().remove(field);
    }
    root["game"] = json!(game.to_string());
    let exercise = |selection| {
        exercise_package(
            selection,
            "shoal",
            "salt_brick",
            "shoal:item:salt",
            "shoal:item:wrap",
        )
    };
    exercise(selection.clone());
    let file = &mut selection["packages"][0]["files"]["data/workshop.json"];
    let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
    book["starts"][0]["life"]["growth"] = json!("experience");
    *file = json!(book.to_string());
    exercise(selection);
}

fn full_bag_at_ten_products(p: Play) -> (Play, Block) {
    let (mut p, at) = supplied(p, 10, 7);
    open(&mut p, 0.);
    load(&mut p);
    // Run the same processor without changing the player's vitals while waiting.
    let proc = p.rules.processor();
    let m = p.sim.cycles.get_mut(&p.instance).unwrap().ports[0]
        .process
        .as_mut()
        .unwrap();
    for _ in 0..6000 {
        assert!(proc.step(m));
    }
    assert_eq!(m.output.as_ref().unwrap().count.get(), 10);
    p.items.workshop.life.as_mut().unwrap().xp = 3;
    p.items.backpack = vec![p.items.backpack[0].clone(); p.rules.capacity];
    (p, at)
}

#[test]
fn smelting_experience_needs_no_reward_space_and_survives_reopening() {
    let (mut p, _) = full_bag_at_ten_products(Play::new(42, false));
    let bag = p.items.backpack.clone();
    let view = panel(&mut p);
    let take = json!({"click":{"slot":["output",0],"right":true}});
    assert_eq!(apply(&mut p, &view, take.clone()), "ok");
    assert_eq!(apply(&mut p, &view, take), "rejected");
    assert_eq!(p.items.backpack, bag);
    assert_eq!(panel(&mut p)["cursor"]["count"], 5);
    let inventory: Value = serde_json::from_str(&p.inventory_view()).unwrap();
    assert_eq!(inventory["experienceOnly"], true);
    assert!(inventory["growth"].is_null());
    assert_eq!(inventory["items"]["workshop"]["life"]["xp"], 4);
    assert_eq!(inventory["items"]["workshop"]["life"]["claimed"], false);
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(WORLD));
    let saved = q.items();
    let mut forged: Value = serde_json::from_str(&saved).unwrap();
    forged["workshop"]["life"]["claimed"] = json!(true);
    assert!(!q.restore_items(&forged.to_string()));
    assert_eq!(saved, q.items());
    q.step(0., 0., 0., false, false, false);
    assert_eq!(open(&mut q, 0.)["output"]["count"], 5);
    click(&mut q, "output", 0, false);
    assert_eq!(q.items.workshop.life.as_ref().unwrap().xp, 4);
    assert_eq!(count(&q, "craftverse:item:glowstone"), 0);
}

#[test]
fn a_blocked_level_reward_cannot_remove_product_or_claim_experience_twice() {
    let (mut p, at) = full_bag_at_ten_products(Play::reward_fixture());
    let inventory: Value = serde_json::from_str(&p.inventory_view()).unwrap();
    assert_eq!(inventory["experienceOnly"], false);
    assert_eq!(inventory["growth"], 2);
    let take = json!({"click":{"slot":["output",0],"right":true}});
    let full = panel(&mut p);
    let before = (p.items(), p.region("simulation"));
    assert_eq!(apply(&mut p, &full, take.clone()), "rejected");
    assert_eq!(before, (p.items(), p.region("simulation")));
    p.items.backpack[0] = None;
    assert_eq!(apply(&mut p, &full, take.clone()), "rejected");
    let updated = panel(&mut p);
    assert_eq!(apply(&mut p, &updated, take), "ok");
    let partial = panel(&mut p);
    assert_eq!(partial["output"]["count"], 5);
    assert_eq!(partial["cursor"]["count"], 5);
    assert_eq!(partial["backpack"][0]["item"], "craftverse:item:glowstone");
    assert_eq!(p.items.workshop.life.as_ref().unwrap().xp, 4);
    assert!(
        p.port_at(at)
            .unwrap()
            .process
            .as_ref()
            .unwrap()
            .recipes_used
            .is_empty()
    );
    click(&mut p, "output", 0, false);
    assert_eq!(panel(&mut p)["cursor"]["count"], 10);
    assert_eq!(p.items.workshop.life.as_ref().unwrap().xp, 4);
}

#[test]
fn bare_hand_break_drops_the_contents_and_pays_for_prior_automated_extraction() {
    let (mut p, at) = official(1, 1);
    open(&mut p, 0.);
    load(&mut p);
    let m = p.sim.cycles.get_mut(&p.instance).unwrap().ports[0]
        .process
        .as_mut()
        .unwrap();
    // Ten completed batches, already collected by automation.
    m.recipes_used.insert(
        "craftverse:process:stone".to_string().try_into().unwrap(),
        10,
    );
    m.slots[1] = None;
    assert!(p.rules.processor().valid(m));
    for step in 1..=1050 {
        p.step(0., 0., 0., false, false, false);
        let dig = p.request_edit(0., PITCH, false, "1").unwrap();
        let result = p.commit_edit(&dig);
        assert_eq!(result, if step == 1050 { "ok" } else { "working" });
    }
    assert!(p.port_at(at).is_none());
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.item.as_str(), "craftverse:item:cobblestone");
    assert_eq!(p.items.workshop.life.as_ref().unwrap().xp, 1);
}

#[test]
fn a_fueled_circuit_machine_requires_its_processing_binding() {
    let mut pack = official_package();
    let data = &mut pack["files"]["data/workshop.json"];
    let mut book: Value = serde_json::from_str(data.as_str().unwrap()).unwrap();
    book["blockUses"]
        .as_array_mut()
        .unwrap()
        .retain(|b| b["kind"] != "processing");
    *data = json!(book.to_string());
    let selection = json!({"root":"craftverse","roots":{"craftverse":"*"},"packages":[pack]});
    assert!(Play::open(42, false, &selection.to_string()).is_none());
}

#[test]
fn furnace_atlas_changes_only_the_front_and_keeps_the_item_cold() {
    let (mut p, at) = official(1, 1);
    let id = "craftverse:block:furnace";
    let mut rows = vec![TileBinding::Block(id.into())];
    for lit in ["false", "true"] {
        for (rotation, facing) in [(0, "north"), (90, "east"), (180, "south"), (270, "west")] {
            rows.push(
                serde_json::from_value(json!({
                    "state":{"id":id,"properties":{"facing":facing,"lit":lit}},
                    "rotation":rotation
                }))
                .unwrap(),
            );
        }
    }
    let (count, layers) = p.bind_tile_models(&rows).unwrap();
    assert_eq!(count, 1);
    assert_eq!(layers[0], [-1; 6]);
    assert_eq!(layers[1], [0, 0, 1, 2, 0, 0]);
    for (i, front) in [5, 0, 4, 1, 5, 0, 4, 1].into_iter().enumerate() {
        let base = 3 * (i as i32 + 1);
        let mut faces = [base, base, base + 1, base + 1, base, base];
        faces[front] = base + 2;
        assert_eq!(layers[i + 2], faces);
    }
    let tile = |p: &Play| {
        let voxel = p.world.get(at).unwrap().unwrap();
        p.materials.entries[voxel.id.index() as usize].render() >> 24
    };
    let item = p
        .materials
        .build
        .iter()
        .position(|(item, _)| item.as_str() == "craftverse:item:furnace")
        .unwrap();
    assert_eq!(tile(&p), 5);
    open(&mut p, 0.);
    load(&mut p);
    tick(&mut p, 1);
    assert_eq!(tile(&p), 9);
    assert_eq!(p.item_tiles()[item], 2);
    if let TileBinding::Oriented { rotation, .. } = &mut rows[1] {
        *rotation = 45;
    }
    assert!(p.bind_tile_models(&rows).is_none());
    assert_eq!(tile(&p), 9);
    tick(&mut p, 899);
    assert_eq!(tile(&p), 5);
}

#[test]
fn furnace_dries_a_wet_sponge_for_reuse() {
    let mut p = Play::new(42, false);
    prepare(
        &mut p,
        json!([
            {"item":"craftverse:item:furnace","count":1},
            {"item":"craftverse:item:wet_sponge","count":1},
            {"item":"craftverse:item:oak_planks","count":1}
        ]),
    );
    place(&mut p, 0.);
    open(&mut p, 0.);
    load(&mut p);
    tick(&mut p, 599);
    assert!(panel(&mut p)["output"].is_null());
    tick(&mut p, 1);
    let done = panel(&mut p);
    assert_eq!(done["slots"], json!([null, null]));
    assert_eq!(apply(&mut p, &done, json!({"quick":["output",0]})), "ok");
    assert_eq!(count(&p, "craftverse:item:sponge"), 1);
}
