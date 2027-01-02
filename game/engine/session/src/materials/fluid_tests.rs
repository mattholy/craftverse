use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload, tick};
use serde_json::{Value, json};

fn place(p: &mut Play, item: &str) {
    p.items.backpack = serde_json::from_value(json!([{"item":item,"count":1}])).unwrap();
    p.input.advance();
    let request = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&request), "ok");
}

#[test]
fn bucket_contact_cools_sources_and_flowing_lava_differently() {
    let open = || Play::new(42, false);
    let mut p = open();
    assert!(p.bind_world("local:save:contact"));
    let [x, y, z] = platform(&mut p);
    let water = p.materials.liquid;
    let lava = p.materials.initial["craftverse:block:lava"];
    // Use a different material from the temporary platform so the floor is journalled.
    let rock = p.materials.initial["craftverse:block:cobblestone"];
    let at = [x + 2, y, z];
    let side = [x + 3, y, z];
    for dx in 0..=4 {
        put(&mut p, [x + dx, y - 1, z], Some(rock));
    }
    put(&mut p, side, Some(water));
    place(&mut p, "craftverse:item:lava_bucket");
    assert_eq!(p.block_name(at).unwrap().name(), "obsidian");
    assert_eq!(p.items.backpack[0].as_ref().unwrap().item.name(), "bucket");
    assert!(p.sim.cycles[&p.instance].secondary.is_empty());

    put(&mut p, at, None);
    put(&mut p, side, Some(lava));
    place(&mut p, "craftverse:item:water_bucket");
    assert_eq!(p.block_name(side).unwrap().name(), "obsidian");
    assert_eq!(p.block_name(at).unwrap().name(), "water");

    // Let a thin stream reach the target before pouring water beside it.
    put(&mut p, at, None);
    put(&mut p, side, None);
    put(&mut p, [x + 4, y, z], Some(lava));
    tick(&mut p, 47);
    assert!(p.block_name(side).is_none());
    tick(&mut p, 1);
    assert!(p.sim.cycles[&p.instance].secondary.contains(&(side, 3)));
    p.input.advance();
    assert_eq!(
        p.command(
            p.epoch(),
            r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.35}"#
        ),
        "rejected"
    );
    assert_eq!(p.block_name(side).unwrap().name(), "lava");
    let mut q = reload(&mut p, open());
    assert!(q.bind_world("local:save:contact"));
    place(&mut q, "craftverse:item:water_bucket");
    assert_eq!(q.block_name(side).unwrap().name(), "cobblestone");
    assert!(
        !q.sim.cycles[&q.instance]
            .secondary
            .iter()
            .any(|v| v.0 == side)
    );
    assert_eq!(q.block_name([x + 4, y, z]).unwrap().name(), "lava");
}

#[test]
fn downward_contact_replaces_only_water_and_never_traps_the_actor() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:down"));
    let [x, y, z] = platform(&mut p);
    let water = p.materials.liquid;
    let lava = p.materials.initial["craftverse:block:lava"];
    let rock = p.materials.initial["craftverse:block:stone"];
    let at = [x, y, z];
    let above = [x, y + 1, z];
    for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
        put(&mut p, [x + dx, y, z + dz], Some(rock));
    }
    put(&mut p, at, Some(water));
    // A terrain source starts outside the active queue.
    p.world.set(Block(above), Some(p.voxel(lava))).unwrap();
    p.fluid_contact(Block(at));
    tick(&mut p, 48);
    assert_eq!(p.block_name(at).unwrap().name(), "water");
    p.actor.body = p.game.actor.body(Block([x + 3, y, z])).unwrap();
    tick(&mut p, 48);
    assert_eq!(p.block_name(at).unwrap().name(), "stone");
    assert_eq!(p.block_name(above).unwrap().name(), "lava");
    assert!(p.sim.cycles[&p.instance].water.is_empty());
    assert_eq!(p.sim.cycles[&p.instance].secondary, [(above, 4)]);
    let saved = serde_json::to_string(&p.sim).unwrap();
    assert!(p.decode_sim(&saved).is_some());
    p.sim
        .cycles
        .get_mut(&p.instance)
        .unwrap()
        .water
        .push((above, 8));
    assert!(
        p.decode_sim(&serde_json::to_string(&p.sim).unwrap())
            .is_none()
    );
    let cycle = p.sim.cycles.get_mut(&p.instance).unwrap();
    cycle.water.clear();
    cycle.secondary[0].1 = 5;
    assert!(
        p.decode_sim(&serde_json::to_string(&p.sim).unwrap())
            .is_none()
    );
}

#[test]
fn standalone_contact_validates_bindings_and_cools_custom_liquid_across_a_seam() {
    let mut selection = brick_pack(false, "cube", &[json!({})]);
    let root = &mut selection["packages"][0];
    let mut game: Value = serde_json::from_str(root["game"].as_str().unwrap()).unwrap();
    let mut resin: Value =
        serde_json::from_str(root["files"]["data/blocks/brine.json"].as_str().unwrap()).unwrap();
    resin["id"] = json!("shoal:block:resin");
    root["files"]["data/blocks/resin.json"] = json!(resin.to_string());
    let book = &mut root["files"]["data/workshop.json"];
    let mut b: Value = serde_json::from_str(book.as_str().unwrap()).unwrap();
    b["items"].as_array_mut().unwrap().push(json!({"id":"shoal:item:resin","limit":1,"places":{"id":"shoal:block:resin","properties":{}}}));
    *book = json!(b.to_string());
    game["fluid"]["renewable"] = json!(true);
    game["fluid"]["contact"] = json!({"other":"shoal:block:resin","volume":3,"interval":6,
        "source":"shoal:block:crust","stream":"shoal:block:crust","downward":"shoal:block:crust"});
    let open = |g: &Value| {
        let mut s = selection.clone();
        s["packages"][0]["game"] = json!(g.to_string());
        Play::open(42, false, &s.to_string())
    };
    for (key, value) in [
        ("other", json!("shoal:block:brine")),
        ("source", json!("shoal:block:crate")),
        ("downward", json!("craftverse:block:stone")),
        ("stream", json!("shoal:block:resin")),
        ("volume", json!(0)),
    ] {
        let mut invalid = game.clone();
        invalid["fluid"]["contact"][key] = value;
        assert!(open(&invalid).is_none(), "{key}");
    }
    let mut p = open(&game).unwrap();
    assert!(p.bind_world("local:save:resin"));
    let [x, y, z] = platform(&mut p);
    let edge = x.div_euclid(16) * 16 + 15;
    p.actor.body = p.game.actor.body(Block([edge - 2, y, z])).unwrap();
    let brine = p.materials.liquid;
    let rock = p.materials.initial["shoal:block:crust"];
    put(&mut p, [edge, y - 1, z], Some(rock));
    put(&mut p, [edge + 1, y, z], Some(brine));
    place(&mut p, "shoal:item:resin");
    let q = reload(&mut p, open(&game).unwrap());
    assert_eq!(
        q.block_name([edge, y, z]).unwrap().as_str(),
        "shoal:block:crust"
    );
    assert_eq!(
        q.block_name([edge + 1, y, z]).unwrap().as_str(),
        "shoal:block:brine"
    );
    assert!(q.sim.cycles[&q.instance].secondary.is_empty());
}

#[test]
fn addon_supports_a_renewable_source_after_reopening() {
    let selection = brick_pack(true, "cube", &[json!({})]).to_string();
    let open = || Play::open(42, false, &selection).unwrap();
    let mut p = open();
    assert!(p.bind_world("local:save:basin"));
    let [x, y, z] = platform(&mut p);
    place(&mut p, "bay:item:brick");
    let centre = [x + 2, y + 1, z];
    let brick = p.materials.initial["bay:block:brick"];
    let water = p.materials.liquid;
    for dz in [-1, 1] {
        put(&mut p, [x + 2, y, z + dz], Some(brick));
        put(&mut p, [x + 2, y + 1, z + dz], Some(water));
    }
    tick(&mut p, 12);
    let mut q = reload(&mut p, open());
    tick(&mut q, 12);
    assert_eq!(
        q.block_name([x + 2, y, z]).unwrap().as_str(),
        "bay:block:brick"
    );
    assert!(q.sim.cycles[&q.instance].water.contains(&(centre, 8)));
}
