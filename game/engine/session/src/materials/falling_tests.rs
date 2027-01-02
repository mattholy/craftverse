use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload, tick};
use serde_json::{Value, json};

const WORLD: &str = "local:save:falling";

fn place(p: &mut Play, item: &str) {
    p.items.backpack = serde_json::from_value(json!([{"item":item,"count":1}])).unwrap();
    p.input.advance();
    let event = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    assert!(p.items.backpack[0].is_none());
}

#[test]
fn unsupported_column_pauses_while_unloaded_and_resumes_once_after_reopen() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let pos = |height| [x + 2, y + height, z];
    let floor = p.materials.initial[&p.game.layers.base];
    put(&mut p, pos(-6), Some(floor));
    let sand = p.materials.initial["craftverse:block:sand"];
    put(&mut p, pos(-1), Some(sand));
    place(&mut p, "craftverse:item:sand");
    for (n, id) in [
        (1, "craftverse:block:red_sand"),
        (2, "craftverse:block:gravel"),
    ] {
        let index = p.materials.initial[id];
        put(&mut p, pos(n), Some(index));
    }
    let column = [0, 1, 2].map(|i| p.world.get(Block(pos(i))).unwrap().unwrap());
    // Mine the lower support from the side, then replace it before takeoff.
    for dx in 0..2 {
        put(&mut p, [x + dx, y - 1, z], None);
    }
    let body = p.actor.body;
    p.actor.body = p.game.actor.body(Block([x, y - 1, z])).unwrap();
    for n in 1..=45 {
        p.input.advance();
        let event = p.request_edit(0., -0.51, false, "0").unwrap();
        assert_eq!(
            p.commit_edit(&event),
            if n == 45 { "ok" } else { "working" }
        );
    }
    assert!(p.world.get(Block(pos(-1))).unwrap().is_none());
    p.actor.body = body;
    tick(&mut p, 5);
    put(&mut p, pos(-1), Some(floor));
    tick(&mut p, 2);
    assert!(p.sim.falls.is_empty());
    put(&mut p, pos(-1), None);
    tick(&mut p, 5);
    assert_eq!(p.world.get(Block(pos(0))).unwrap(), Some(column[0]));
    tick(&mut p, 15);
    assert_eq!(p.sim.falls[&p.instance].moving.len(), 3);
    let snapshot = p.region("simulation").unwrap();
    assert!(p.decode_sim(&snapshot).is_some());
    let invalid = snapshot.replacen("craftverse:block:red_sand", "craftverse:block:stone", 1);
    assert_ne!(invalid, snapshot);
    assert!(p.decode_sim(&invalid).is_none());
    p.actor.body = p.game.actor.body(Block([x + 128, y, z])).unwrap();
    p.stream();
    assert!(!p.loaded.contains(&Block(pos(0)).into()));
    let before = serde_json::to_string(&p.sim.falls).unwrap();
    tick(&mut p, 90);
    assert_eq!(serde_json::to_string(&p.sim.falls).unwrap(), before);
    p.actor.body = body;
    let mut q = reload(&mut p, Play::new(42, false));
    assert_eq!(serde_json::to_string(&q.sim.falls).unwrap(), before);
    tick(&mut q, 150);
    assert!(q.sim.falls.is_empty());
    let q = reload(&mut q, Play::new(42, false));
    for n in -5..=2 {
        assert_eq!(
            q.world.get(Block(pos(n))).unwrap(),
            column.get((n + 5) as usize).copied()
        );
    }
    assert!(q.sim.falls.is_empty());
    assert_eq!(q.sim.drops[&q.instance].len(), 1);
}

fn falling_pack(addon: bool, delay: Value) -> String {
    let mut selection = brick_pack(addon, "cube", &[json!({})]);
    if !addon {
        let root = &mut selection["packages"][0]["game"];
        let mut game: Value = serde_json::from_str(root.as_str().unwrap()).unwrap();
        for binding in ["returnGate", "fire"] {
            game.as_object_mut().unwrap().remove(binding);
        }
        *root = json!(game.to_string());
    }
    let file = if addon {
        "data/blocks/brick.json"
    } else {
        "data/blocks/salt_brick.json"
    };
    let source = &mut selection["packages"][0]["files"][file];
    let mut block: Value = serde_json::from_str(source.as_str().unwrap()).unwrap();
    block["definition"]["fallDelay"] = delay;
    *source = json!(block.to_string());
    selection.to_string()
}

#[test]
fn addon_and_standalone_falling_bricks_keep_their_own_state() {
    for delay in [json!(null), json!(0), json!(256)] {
        assert!(Play::open(42, false, &falling_pack(false, delay)).is_none());
    }
    for (addon, item) in [(true, "bay:item:brick"), (false, "shoal:item:salt_brick")] {
        let pack = falling_pack(addon, json!(3));
        let open = || Play::open(42, false, &pack).expect(item);
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let floor = p.materials.initial[&p.game.layers.base];
        let pos = |n| [x + 2, y + n, z];
        put(&mut p, pos(-4), Some(floor));
        place(&mut p, item);
        let brick = p.world.get(Block(pos(0))).unwrap().unwrap();
        put(&mut p, pos(-1), None);
        tick(&mut p, 2);
        let mut q = reload(&mut p, open());
        assert_eq!(q.world.get(Block(pos(0))).unwrap(), Some(brick));
        tick(&mut q, 1);
        assert!(q.world.get(Block(pos(0))).unwrap().is_none());
        tick(&mut q, 100);
        assert_eq!(q.world.get(Block(pos(-3))).unwrap(), Some(brick));
        assert!(q.sim.falls.is_empty() && q.sim.drops.is_empty());
    }
}

#[test]
fn addon_and_standalone_bricks_substitute_one_drop_table_per_break() {
    for (namespace, item) in [
        ("bay", "bay:item:brick"),
        ("shoal", "shoal:item:salt_brick"),
    ] {
        let mut selection = brick_pack(namespace == "bay", "cube", &[json!({})]);
        let file = &mut selection["packages"][0]["files"]["data/workshop.json"];
        let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
        let g = &mut book["gathering"];
        let pair = format!("{namespace}:loot_table:pair");
        g["tables"].as_array_mut().unwrap().push(json!({
            "id":pair,"drops":[{"stack":{"item":item,"count":2}}]
        }));
        g["harvest"].as_array_mut().unwrap().last_mut().unwrap()["chanceTable"] =
            json!({"percent":50,"table":pair});
        *file = json!(book.to_string());
        let open = || Play::open(42, false, &selection.to_string()).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        platform(&mut p);
        for _ in 0..12 {
            place(&mut p, item);
            p.input.advance();
            let event = p.request_edit(0., -0.51, false, "0").unwrap();
            assert_eq!(p.commit_edit(&event), "ok");
            assert_eq!(p.commit_edit(&event), "stale");
        }
        let q = reload(&mut p, open());
        let drops = &q.sim.drops[&q.instance];
        assert_eq!(drops.len(), 12);
        assert!(drops.iter().all(|d| d.stack.item.as_str() == item));
        let counts: std::collections::BTreeSet<_> =
            drops.iter().map(|d| d.stack.count.get()).collect();
        assert_eq!(counts, [1, 2].into());
    }
}

#[test]
fn falling_displaces_only_the_landing_water_and_never_overwrites_a_torch() {
    let mut p = Play::new(42, false);
    let [x, y, z] = platform(&mut p);
    let water = p.materials.liquid;
    let sand = p.materials.initial["craftverse:block:red_sand"];
    let torch = p.materials.initial["craftverse:block:torch"];
    let base = p.materials.initial[&p.game.layers.base];
    put(&mut p, [x + 2, y - 2, z], Some(base));
    for level in [y - 1, y] {
        for [dx, dz] in [[-1, 0], [1, 0], [0, -1], [0, 1]] {
            put(&mut p, [x + 2 + dx, level, z + dz], Some(base));
        }
        put(&mut p, [x + 2, level, z], Some(water));
    }
    put(&mut p, [x + 2, y + 2, z], Some(sand));
    put(&mut p, [x + 4, y, z], Some(torch));
    put(&mut p, [x + 4, y + 2, z], Some(sand));
    // One landing needs a pickup slot, the other only a terrain edit.
    let mut full =
        vec![
            Some(serde_json::from_value(json!({"item":"craftverse:item:sand","count":1})).unwrap());
            256
        ];
    assert!(
        p.sim
            .return_drops(&p.instance, Block([x, y, z]), full.iter_mut(), true)
    );
    tick(&mut p, 150);
    assert_eq!(p.sim.falls[&p.instance].moving.len(), 1);
    assert_eq!(p.sim.drops.remove(&p.instance).unwrap().len(), 256);
    tick(&mut p, 2);
    assert!(p.sim.falls.is_empty());
    let remaining = &p.sim.cycles[&p.instance].water;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].0, [x + 2, y, z]);
    assert_eq!(
        p.world.get(Block([x + 2, y, z])).unwrap(),
        Some(p.voxel(water))
    );
    assert_eq!(
        p.world.get(Block([x + 2, y - 1, z])).unwrap(),
        Some(p.voxel(sand))
    );
    assert_eq!(
        p.world.get(Block([x + 4, y, z])).unwrap(),
        Some(p.voxel(torch))
    );
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.item.name(), "red_sand");
}

#[test]
fn falling_moves_once_for_two_guests() {
    let mut p = Play::new(42, false);
    let [x, y, z] = p.actor.body.origin().0.0;
    let peers = [("player/anna", "1"), ("player/ben", "2")];
    for (key, id) in peers {
        assert!(p.admit("room", key, id, "", true));
    }
    let sand = p.materials.initial["craftverse:block:gravel"];
    let at = [x, y + 4, z];
    put(&mut p, at, Some(sand));
    p.party_tick(true);
    assert!(p.world.get(Block(at)).unwrap().is_some());
    p.party_tick(true);
    assert!(p.world.get(Block(at)).unwrap().is_none());
    p.party_tick(true);
    let views = peers.map(|(key, id)| {
        let patch: Value = serde_json::from_str(&p.patch_for(key, id).unwrap()).unwrap();
        patch["falling"].clone()
    });
    assert_eq!(views[0], views[1]);
    assert_eq!(views[0].as_array().unwrap().len(), 1);
    assert!(views[0][0][0][1].as_f64().unwrap() < at[1] as f64);
}

#[test]
fn hanging_tip_fills_below_then_falls_once_when_its_support_breaks() {
    let mut p = Play::new(42, false);
    let [x, y, z] = platform(&mut p);
    let at = |d| [x + 2, y + d, z];
    for (d, name) in [
        (0, "cauldron"),
        (5, "stone"),
        (6, "water"),
        (4, "pointed_dripstone"),
    ] {
        let i = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        put(&mut p, at(d), Some(i));
    }
    tick(&mut p, 8);
    assert!(p.sim.falls.is_empty());
    for _ in 0..810 {
        if p.block_name(at(0)).unwrap().name() == "water_cauldron" {
            break;
        }
        tick(&mut p, 1);
    }
    assert_eq!(p.block_name(at(0)).unwrap().name(), "water_cauldron");
    put(&mut p, at(6), None);
    put(&mut p, at(5), None);
    tick(&mut p, 90);
    assert!(p.sim.falls.is_empty());
    assert!(p.block_name(at(4)).is_none());
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.item.name(), "pointed_dripstone");
}
