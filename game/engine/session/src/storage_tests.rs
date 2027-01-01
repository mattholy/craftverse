//! Exercise world storage through the player's ray, revision and inventory.
use super::*;
use flow::tests::{put, reload, tick};
use serde_json::{Value, json};
use table_pack_tests::{click, count, panel};

const WORLD: &str = "local:save:storage";
const USE: &str = r#"{"verb":"use","slot":0,"yaw":0,"pitch":-1}"#;
const PITCH: f32 = -1.;

fn place(p: &mut Play) -> Block {
    let event = p.request_edit(0., -0.48, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    p.step(0., 0., 0., false, false, false);
    let at = p.pick(0., PITCH).unwrap().block;
    assert_eq!(p.block_name(at.0).unwrap().name(), "chest");
    at
}

#[cfg(test)]
fn setup() -> (Play, Block) {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    p.items.backpack = serde_json::from_value(json!([
        {"item":"craftverse:item:chest","count":2},
        {"item":"craftverse:item:oak_planks","count":5},
        {"item":"craftverse:item:stick","count":2},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":47}
    ]))
    .unwrap();
    let at = place(&mut p);
    (p, at)
}

fn open(p: &mut Play) -> Value {
    assert_eq!(p.command(p.epoch(), USE), "ok");
    let view = panel(p);
    assert_eq!(view["kind"], "storage");
    assert_eq!(view["slots"].as_array().unwrap().len(), 27);
    assert!(view["revision"].is_u64() && view["output"].is_null());
    view
}

fn apply(p: &mut Play, view: &Value, action: Value) -> String {
    let request = json!({"table":{"revision":view["revision"],"action":action}});
    p.command(p.epoch(), &request.to_string())
}

#[test]
fn storage_checks_the_lid_at_open_and_again_before_each_transfer() {
    let (mut p, at) = setup();
    let above = flow::around(at.0)[5];
    let stone = p.materials.initial["craftverse:block:stone"];
    let glass = p.materials.initial["craftverse:block:glass"];
    put(&mut p, above, Some(glass));
    // The ray still hits the front of the chest, not the block on top.
    assert_eq!(p.pick(0., PITCH).unwrap().block, at);
    open(&mut p);
    click(&mut p, "backpack", 1, true);
    let held = panel(&mut p);
    assert_eq!(held["cursor"]["count"], 3);
    put(&mut p, above, Some(stone));
    assert_eq!(p.pick(0., PITCH).unwrap().block, at);
    let put_away = json!({"click":{"slot":["grid",26],"right":false}});
    assert_eq!(apply(&mut p, &held, put_away), "rejected");
    assert!(panel(&mut p).is_null());
    assert_eq!(count(&p, "craftverse:item:oak_planks"), 5);
    assert_eq!(p.command(p.epoch(), USE), "rejected");
    assert!(panel(&mut p).is_null());
    put(&mut p, above, Some(glass));
    assert_eq!(open(&mut p)["slots"], json!(vec![Value::Null; 27]));
}

#[test]
fn storage_gestures_are_atomic_and_cannot_craft_or_use_private_slots() {
    let (mut p, _) = setup();
    open(&mut p);
    click(&mut p, "backpack", 1, false);
    let held = panel(&mut p);
    for bad in [
        json!({"spread":{"slots":[["grid",26],["grid",27]],"right":true}}),
        json!({"hotbar":{"from":["grid",26],"index":9}}),
        json!({"click":{"slot":["chest",0],"right":false}}),
        json!({"quick":["kiln",0]}),
        json!({"recipe":"craftverse:recipe:stick"}),
        json!("craft"),
        json!("craft_all"),
    ] {
        assert_eq!(apply(&mut p, &held, bad), "rejected");
        assert_eq!(panel(&mut p), held);
    }
    assert_eq!(p.command(p.epoch(), r#""table_book""#), "rejected");
    let spread = json!({"spread":{"slots":[["grid",0],["grid",26]],"right":false}});
    assert_eq!(apply(&mut p, &held, spread.clone()), "ok");
    assert_eq!(apply(&mut p, &held, spread), "rejected");
    let filled = panel(&mut p);
    assert_eq!(filled["slots"][0]["count"], 2);
    assert_eq!(filled["slots"][26]["count"], 2);
    assert_eq!(filled["cursor"]["count"], 1);
    // Checkpoint with a carried remainder. Only the cursor is returned.
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(WORLD));
    assert!(panel(&mut q).is_null());
    let recovered = open(&mut q);
    assert_eq!(recovered["slots"], filled["slots"]);
    assert!(recovered["cursor"].is_null());
    assert_eq!(count(&q, "craftverse:item:oak_planks"), 1);
    let swap = json!({"hotbar":{"from":["grid",26],"index":3}});
    assert_eq!(apply(&mut q, &recovered, swap), "ok");
    let swapped = panel(&mut q);
    assert_eq!(swapped["slots"][26], held["backpack"][3]);
    assert_eq!(swapped["backpack"][3], filled["slots"][26]);
    assert_eq!(apply(&mut q, &swapped, json!({"quick":["grid",0]})), "ok");
    assert_eq!(count(&q, "craftverse:item:oak_planks"), 5);
}

#[test]
fn hopper_extraction_invalidates_an_already_displayed_stack() {
    let (mut p, Block([x, y, z])) = setup();
    let circuit = p.game.circuit.as_ref().unwrap();
    let index = p.materials.initial[&circuit.hopper];
    let interval = usize::from(circuit.interval);
    let hopper = [x + 1, y, z];
    put(&mut p, hopper, Some(index));
    p.track_port(Block(hopper), Some(p.voxel(index)));
    let empty = open(&mut p);
    assert_eq!(apply(&mut p, &empty, json!({"quick":["backpack",2]})), "ok");
    let two = panel(&mut p);
    assert_eq!(two["slots"][0]["count"], 2);
    tick(&mut p, interval);
    let take = json!({"quick":["grid",0]});
    assert_eq!(apply(&mut p, &two, take.clone()), "rejected");
    let one = panel(&mut p);
    assert_ne!(one["revision"], two["revision"]);
    assert_eq!(one["slots"][0]["count"], 1);
    assert_eq!(apply(&mut p, &one, take), "ok");
    assert!(panel(&mut p)["slots"][0].is_null());
    assert_eq!(count(&p, "craftverse:item:stick"), 1);
    let duct = p.sim.cycles[&p.instance]
        .ports
        .iter()
        .find(|p| p.at == hopper)
        .unwrap();
    assert_eq!(
        serde_json::to_value(&duct.cargo[0]).unwrap(),
        one["slots"][0]
    );
}

fn dig_step(p: &mut Play, result: &str) {
    p.step(0., 0., 0., false, false, false);
    let event = p.request_edit(0., PITCH, false, "8").unwrap();
    assert_eq!(p.commit_edit(&event), result);
    assert_eq!(p.commit_edit(&event), "stale");
}

#[test]
fn a_queue_with_space_for_only_the_chest_keeps_the_entire_block_intact() {
    let (mut p, at) = setup();
    let empty = open(&mut p);
    assert_eq!(apply(&mut p, &empty, json!({"quick":["backpack",2]})), "ok");
    let stored = panel(&mut p);
    for _ in 1..225 {
        dig_step(&mut p, "working");
    }
    let mut drops = vec![p.items.backpack[0].clone(); 255];
    assert!(p.sim.return_drops(&p.instance, at, drops.iter_mut(), true));
    dig_step(&mut p, "full");
    assert_eq!(p.sim.drops[&p.instance].len(), 255);
    let still_stored = open(&mut p);
    assert_eq!(still_stored["slots"], stored["slots"]);
    assert_eq!(still_stored["backpack"], stored["backpack"]);
}

#[test]
fn nonempty_chest_drops_once_with_a_full_bag_and_replacement_is_empty() {
    let (mut p, at) = setup();
    open(&mut p);
    for (from, to) in [(1, 0), (3, 26)] {
        click(&mut p, "backpack", from, false);
        click(&mut p, "grid", to, false);
    }
    let dirt = serde_json::from_value(json!({"item":"craftverse:item:dirt","count":64})).unwrap();
    p.items.backpack.fill(Some(dirt));
    p.items.backpack[0] =
        serde_json::from_value(json!({"item":"craftverse:item:chest","count":64})).unwrap();
    let old = panel(&mut p);
    // Keep the first viewer's grant while a second input breaks and replaces
    // the chest. The block id and coordinates alone must not revive that grant.
    let viewer = p.input.panel.take();
    for _ in 1..225 {
        dig_step(&mut p, "working");
    }
    dig_step(&mut p, "ok");
    assert!(p.block_name(at.0).is_none());
    let check_drops = |p: &Play, chest: bool| {
        let drops = &p.sim.drops[&p.instance];
        assert_eq!(drops.len(), 2 + usize::from(chest));
        if chest {
            assert!(
                drops
                    .iter()
                    .any(|d| d.stack.item.name() == "chest" && d.stack.count.get() == 1)
            );
        }
        for stack in [&old["slots"][0], &old["slots"][26]] {
            assert!(
                drops
                    .iter()
                    .any(|d| serde_json::to_value(&d.stack).unwrap() == *stack)
            );
        }
    };
    for _ in 0..31 {
        p.step(0., 0., 0., false, false, false);
    }
    assert_eq!(p.items.backpack.len(), p.rules.capacity);
    assert!(p.items.backpack.iter().all(Option::is_some));
    check_drops(&p, true);
    assert_eq!(place(&mut p), at);
    // Placing one chest opens up room for the old block drop on the next step.
    assert_eq!(count(&p, "craftverse:item:chest"), 64);
    check_drops(&p, false);
    p.input.panel = viewer;
    assert!(panel(&mut p).is_null());
    let new = open(&mut p);
    assert_eq!(new["slots"], json!(vec![Value::Null; 27]));
    assert_eq!(
        apply(&mut p, &old, json!({"quick":["backpack",1]})),
        "rejected"
    );
    assert_eq!(panel(&mut p), new);
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(WORLD));
    assert_eq!(open(&mut q)["slots"], new["slots"]);
    check_drops(&q, false);
}

#[test]
fn quick_transfer_leaves_overflow_and_invalid_storage_records_cannot_load() {
    let (mut p, _) = setup();
    let cargo = &mut p.sim.cycles.get_mut(&p.instance).unwrap().ports[0].cargo;
    cargo.fill(serde_json::from_value(json!({"item":"craftverse:item:dirt","count":64})).unwrap());
    cargo[26] =
        serde_json::from_value(json!({"item":"craftverse:item:oak_planks","count":63})).unwrap();
    let before = open(&mut p);
    let store = json!({"quick":["backpack",1]});
    assert_eq!(apply(&mut p, &before, store.clone()), "ok");
    let full = panel(&mut p);
    assert_eq!(full["backpack"][1]["count"], 4);
    assert_eq!(full["slots"][26]["count"], 64);
    assert_eq!(apply(&mut p, &full, store), "rejected");
    assert_eq!(panel(&mut p), full);

    let saved = p.region("simulation").unwrap();
    assert!(p.inspect_region("simulation", &saved));
    for shorten in [true, false] {
        let mut bad: Value = serde_json::from_str(&saved).unwrap();
        let cargo = &mut bad["cycles"][p.instance.as_str()]["ports"][0]["cargo"];
        if shorten {
            cargo.as_array_mut().unwrap().pop();
        } else {
            cargo[0]["count"] = json!(65);
        }
        // Serialize in canonical field order to exercise validation of the slots.
        let sim: climate::Simulation = serde_json::from_value(bad).unwrap();
        assert!(!p.inspect_region("simulation", &serde_json::to_string(&sim).unwrap()));
    }
    assert_eq!(p.region("simulation").unwrap(), saved);
}

#[test]
fn a_double_slab_obstructs_a_chest_but_a_single_half_does_not() {
    let (mut p, at) = setup();
    let above = flow::around(at.0)[5];
    for layer in ["bottom", "top", "double"] {
        let id = p
            .materials
            .entries
            .iter()
            .position(|entry| {
                entry.state.id.name() == "oak_slab" && entry.state.properties["type"] == layer
            })
            .unwrap();
        put(&mut p, above, Some(id));
        let expected = if layer == "double" { "rejected" } else { "ok" };
        assert_eq!(p.command(p.epoch(), USE), expected);
        p.close_panel();
    }
}

#[test]
fn paired_storage_keeps_the_occupied_half_when_its_neighbor_is_broken() {
    let (mut p, at) = setup();
    open(&mut p);
    click(&mut p, "backpack", 1, false);
    click(&mut p, "grid", 26, false);
    p.close_panel();
    p.input.advance();
    let turn = -0.55;
    let event = p.request_edit(turn, -0.48, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    let other = p.pick(turn, -0.48).unwrap().block;
    assert_eq!(p.storage_pair(at), Some(Some([other, at])));
    assert_eq!(p.command(p.epoch(), USE), "ok");
    let view = panel(&mut p);
    assert_eq!(view["slots"][53]["count"], 5);
    let stone = p.materials.initial["craftverse:block:stone"];
    let above = flow::around(other.0)[5];
    put(&mut p, above, Some(stone));
    assert_eq!(
        apply(&mut p, &view, json!({"quick":["grid",53]})),
        "rejected"
    );
    assert_eq!(p.command(p.epoch(), USE), "rejected");
    put(&mut p, above, None);
    assert_eq!(p.command(p.epoch(), USE), "ok");
    click(&mut p, "backpack", 2, false);
    click(&mut p, "grid", 0, false);
    let snapshot = panel(&mut p);
    assert_eq!(snapshot["slots"][0]["count"], 2);
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(WORLD));
    assert_eq!(
        q.command(
            q.epoch(),
            r#"{"verb":"use","slot":0,"yaw":-0.55,"pitch":-0.48}"#
        ),
        "ok"
    );
    assert_eq!(panel(&mut q)["slots"], snapshot["slots"]);
    q.close_panel();
    for i in 1..=225 {
        q.input.advance();
        let event = q.request_edit(turn, -0.48, false, "0").unwrap();
        assert_eq!(
            q.commit_edit(&event),
            if i == 225 { "ok" } else { "working" }
        );
    }
    assert_eq!(q.storage_pair(at), Some(None));
    assert_eq!(open(&mut q)["slots"][26]["count"], 5);
    let drops = &q.sim.drops[&q.instance];
    assert_eq!(drops.len(), 2);
    assert!(
        drops
            .iter()
            .any(|d| d.stack.item.name() == "stick" && d.stack.count.get() == 2)
    );
    let mut r = reload(&mut q, Play::new(42, false));
    assert!(r.bind_world(WORLD));
    assert_eq!(open(&mut r)["slots"][26]["count"], 5);
    assert!(r.port_at(other).is_none());
}
