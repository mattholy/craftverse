use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload};
use serde_json::{Value, json};

#[test]
fn addon_and_standalone_containers_exchange_atomically() {
    for (ns, liquid) in [
        ("bay", "craftverse:block:water"),
        ("shoal", "shoal:block:brine"),
    ] {
        let mut selection = brick_pack(ns == "bay", "cube", &[json!({})]);
        let files = &mut selection["packages"][0]["files"];
        let vial = format!("{ns}:item:vial");
        let sample = format!("{ns}:item:sample");
        let base = format!("{ns}:block:base_tile");
        let finish = format!("{ns}:block:patina");
        for (id, tint) in [(&base, 90), (&finish, 190)] {
            let tile = json!({"id":id,"name":"Tile","definition":{
                "model":"cube","collision":"full","initial":{},"queue":"opaque",
                "color":[42,tint,80],"states":[{"properties":{},"brightness":0}]}});
            files[format!("data/blocks/{}.json", id.split(':').next_back().unwrap())] =
                json!(tile.to_string());
        }
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        book["items"].as_array_mut().unwrap().extend([
            json!({"id":vial,"limit":16}),
            json!({"id":sample,"limit":1}),
        ]);
        let pot = format!("{ns}:item:pot");
        let full = format!("{ns}:item:full_pot");
        book["items"].as_array_mut().unwrap().extend([
            json!({"id":pot,"limit":16}),
            json!({"id":full,"limit":1,"places":{"id":finish,"properties":{}}}),
        ]);
        let scoop = json!({"item":pot,"block":finish,"output":full,"collect":true});
        let fill = json!({"item":vial,"block":liquid,"output":sample});
        let apply = json!({"item":sample,"block":base,"result":finish,"output":vial});
        let open = |rules: Value| {
            let mut s = selection.clone();
            let mut b = book.clone();
            b["gathering"]["exchanges"] = rules;
            s["packages"][0]["files"][path] = json!(b.to_string());
            Play::open(42, false, &s.to_string())
        };
        assert!(open(json!([fill, fill])).is_none());
        let mut invalid = apply.clone();
        invalid["result"] = json!(liquid);
        assert!(open(json!([invalid])).is_none());
        assert!(open(json!([{"item":pot,"block":base,"output":full,"collect":true}])).is_none());
        assert!(
            open(json!([{"item":pot,"block":finish,"result":base,"output":full,"collect":true}]))
                .is_none()
        );
        let start = || open(json!([fill, apply, scoop])).unwrap();
        let mut p = start();
        assert!(p.bind_world("local:save:exchange"));
        let [x, y, z] = platform(&mut p);
        let at = [x + 2, y, z];
        let water = p.materials.liquid;
        let tile = p.materials.initial[base.as_str()];
        put(&mut p, at, Some(water));
        let use_item = |p: &mut Play| {
            p.command(
                p.epoch(),
                r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.51}"#,
            )
        };
        let stack = serde_json::from_value(json!({"item":vial,"count":2})).unwrap();
        p.items.backpack = vec![Some(stack); p.rules.capacity];
        let before = p.items();
        assert_eq!(use_item(&mut p), "full");
        assert_eq!(p.items(), before);
        p.items.backpack[0].as_mut().unwrap().count = std::num::NonZeroU16::MIN;
        assert_eq!(use_item(&mut p), "ok");
        assert_eq!(p.items.backpack[0].as_ref().unwrap().item.as_str(), sample);
        p.input.advance();
        put(&mut p, at, Some(tile));
        p.set_permissions(Permissions {
            place: false,
            ..Permissions::LOCAL
        });
        assert_eq!(use_item(&mut p), "rejected");
        assert_eq!(p.block_name(at).unwrap().as_str(), base);
        p.set_permissions(Permissions::LOCAL);
        assert_eq!(use_item(&mut p), "ok");
        let mut q = reload(&mut p, start());
        assert_eq!(q.block_name(at).unwrap().as_str(), finish);
        assert_eq!(q.items.backpack[0].as_ref().unwrap().item.as_str(), vial);
        assert!(q.bind_world("local:save:exchange"));
        q.items.backpack[0] = serde_json::from_value(json!({"item":pot,"count":1})).unwrap();
        assert_eq!(use_item(&mut q), "ok");
        assert!(q.block_name(at).is_none());
        let mut r = reload(&mut q, start());
        assert!(r.bind_world("local:save:exchange"));
        assert_eq!(r.items.backpack[0].as_ref().unwrap().item.as_str(), full);
        let support = r.materials.initial[base.as_str()];
        put(&mut r, [x + 2, y - 1, z], Some(support));
        let event = r.request_edit(0., -0.68, true, "0").unwrap();
        assert_eq!(r.commit_edit(&event), "ok");
        assert_eq!(r.block_name(at).unwrap().as_str(), finish);
        assert_eq!(r.items.backpack[0].as_ref().unwrap().item.as_str(), pot);
    }
}

#[test]
fn buckets_take_only_full_cells_and_return_after_a_committed_placement() {
    let mut p = Play::new(42, false);
    let world = "local:save:bucket";
    assert!(p.bind_world(world));
    let [x, y, z] = platform(&mut p);
    let at = [x + 2, y, z];
    let base = p.materials.initial["craftverse:block:cobblestone"];
    put(&mut p, [x + 2, y - 1, z], Some(base));
    let scoop = |p: &mut Play| {
        p.command(
            p.epoch(),
            r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.51}"#,
        )
    };
    let pour = |p: &mut Play| {
        p.input.advance();
        let e = p.request_edit(0., -0.68, true, "0").unwrap();
        let result = p.commit_edit(&e);
        assert_eq!(p.commit_edit(&e), "stale");
        result
    };
    let bucket =
        serde_json::from_value(json!({"item":"craftverse:item:bucket","count":16})).unwrap();
    p.items.backpack = vec![Some(bucket); p.rules.capacity];
    let water = p.materials.liquid;
    put(&mut p, at, Some(water));
    let before = p.items();
    assert_eq!(scoop(&mut p), "full");
    assert_eq!(before, p.items());
    p.items.backpack.truncate(1);
    p.items.backpack[0].as_mut().unwrap().count = std::num::NonZeroU16::MIN;
    p.sim
        .cycles
        .get_mut(&p.instance)
        .unwrap()
        .water
        .iter_mut()
        .find(|v| v.0 == at)
        .unwrap()
        .1 = 1;
    assert_eq!(scoop(&mut p), "rejected");
    assert_eq!(p.block_name(at).unwrap().name(), "water");
    p.set_permissions(Permissions {
        dig: false,
        ..Permissions::LOCAL
    });
    p.track_water(Block(at), Some(p.voxel(water)));
    assert_eq!(scoop(&mut p), "rejected");
    p.set_permissions(Permissions::LOCAL);
    for name in ["water", "lava", "powder_snow"] {
        let i = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        if name != "water" {
            put(&mut p, at, Some(i));
        }
        p.input.advance();
        assert_eq!(scoop(&mut p), "ok");
        assert!(p.block_name(at).is_none());
        assert!(!p.sim.cycles[&p.instance].water.iter().any(|v| v.0 == at));
        assert_eq!(
            p.items.backpack[0].as_ref().unwrap().item.name(),
            format!("{name}_bucket")
        );
        if name == "water" {
            p = reload(&mut p, Play::new(42, false));
            assert!(p.bind_world(world));
            p.set_permissions(Permissions {
                use_items: false,
                ..Permissions::LOCAL
            });
            assert_eq!(pour(&mut p), "rejected");
            assert!(p.block_name(at).is_none());
            p.set_permissions(Permissions::LOCAL);
        }
        assert_eq!(pour(&mut p), "ok");
        assert_eq!(p.items.backpack[0].as_ref().unwrap().item.name(), "bucket");
        assert_eq!(p.block_name(at).unwrap().name(), name);
        if name == "water" {
            assert!(p.sim.cycles[&p.instance].water.contains(&(at, 8)));
        }
        put(&mut p, at, None);
    }
}

#[test]
fn sponge_absorbs_connected_water_across_a_seam_and_drains_the_flow_queue() {
    let mut p = Play::new(42, false);
    let world = "local:save:sponge";
    assert!(p.bind_world(world));
    let [x, y, z] = platform(&mut p);
    let edge = x.div_euclid(16) * 16 + 15;
    p.actor.body = p.game.actor.body(Block([edge - 2, y, z])).unwrap();
    let at = [edge, y, z];
    let rock = p.materials.initial["craftverse:block:stone"];
    put(&mut p, [edge, y - 1, z], Some(rock));
    let water = p.materials.liquid;
    for i in 1..=8 {
        put(&mut p, [edge + i, y, z], Some(water));
    }
    put(&mut p, [edge, y, z + 2], Some(water));
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:sponge","count":1}])).unwrap();
    let e = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&e), "ok");
    assert_eq!(p.block_name(at).unwrap().name(), "wet_sponge");
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(world));
    for i in 1..=7 {
        assert_eq!(q.world.get(Block([edge + i, y, z])), Ok(None));
    }
    for pos in [[edge + 8, y, z], [edge, y, z + 2]] {
        assert_eq!(q.block_name(pos).unwrap().name(), "water");
    }
    assert_eq!(q.sim.cycles[&q.instance].water.len(), 2);
    for n in 1..=54 {
        q.input.advance();
        let e = q.request_edit(0., -0.51, false, "0").unwrap();
        assert_eq!(q.commit_edit(&e), if n == 54 { "ok" } else { "working" });
    }
    assert_eq!(q.sim.drops[&q.instance][0].stack.item.name(), "wet_sponge");
}

#[test]
fn absorbent_packs_limit_capacity_and_reject_invalid_pairs() {
    for ns in ["bay", "shoal"] {
        let mut s = brick_pack(ns == "bay", "cube", &[json!({})]);
        let files = &mut s["packages"][0]["files"];
        let dry = format!("{ns}:block:foam");
        let wet = format!("{ns}:block:damp");
        for (name, id) in [("foam", &dry), ("damp", &wet)] {
            let tile = json!({"id":id,"name":"Foam","definition":{
                "model":"cube","collision":"full","queue":"opaque","initial":{},
                "color":[42,85,127],"states":[{"properties":{},"brightness":0}]}});
            files[format!("data/blocks/{name}.json")] = json!(tile.to_string());
        }
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        let tool = format!("{ns}:item:foam");
        book["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":tool,"limit":16,"places":{"id":dry,"properties":{}}}));
        let mut open = |pairs: Value| {
            book["gathering"]["absorbents"] = pairs;
            s["packages"][0]["files"][path] = json!(book.to_string());
            Play::open(42, false, &s.to_string())
        };
        let pair = json!({"dry":dry,"wet":wet,"radius":3,"capacity":1});
        assert!(open(json!([pair, pair])).is_none());
        for (key, value) in [
            ("capacity", json!(65)),
            ("radius", json!(0)),
            ("wet", json!("craftverse:block:dirt")),
            ("wet", json!(dry)),
        ] {
            let mut bad = pair.clone();
            bad[key] = value;
            assert!(open(json!([bad])).is_none());
        }
        let mut p = open(json!([pair])).unwrap();
        assert!(p.bind_world("local:save:absorb"));
        let [x, y, z] = platform(&mut p);
        let water = p.materials.liquid;
        for dx in [3, 4] {
            put(&mut p, [x + dx, y, z], Some(water));
        }
        p.items.backpack = serde_json::from_value(json!([{"item":tool,"count":1}])).unwrap();
        let e = p.request_edit(0., -0.68, true, "0").unwrap();
        assert_eq!(p.commit_edit(&e), "ok");
        let q = reload(&mut p, open(json!([pair])).unwrap());
        assert_eq!(q.block_name([x + 2, y, z]).unwrap().as_str(), wet);
        assert_eq!(q.world.get(Block([x + 3, y, z])), Ok(None));
        assert_eq!(q.world.get(Block([x + 4, y, z])), Ok(Some(q.voxel(water))));
    }
}

#[test]
fn sponge_reacts_to_flow_and_evaporates_on_nether_placement() {
    let mut p = Play::new(2027, false);
    assert!(p.bind_world("local:save:absorb"));
    let [x, y, z] = platform(&mut p);
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:sponge","count":1}])).unwrap();
    let event = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    let at = [x + 2, y, z];
    assert_eq!(p.block_name(at).unwrap().name(), "sponge");
    let water = p.materials.liquid;
    put(&mut p, [x + 3, y + 1, z], Some(water));
    crate::flow::tests::tick(&mut p, 12);
    assert_eq!(p.block_name(at).unwrap().name(), "wet_sponge");
    assert!(p.sim.cycles[&p.instance].water.is_empty());

    assert_eq!(
        p.command(p.epoch(), r#"{"travel":"craftverse:world:nether"}"#),
        "ok"
    );
    while p.stream() {}
    let Block([x, y, z]) = p.actor.body.origin().0;
    for dx in 0..=2 {
        for dy in 0..=1 {
            let pos = [x + dx, y + dy, z];
            if p.block_name(pos).is_some() {
                put(&mut p, pos, None);
            }
        }
    }
    let rock = p.materials.initial["craftverse:block:stone"];
    if p.block_name([x + 2, y - 1, z]).is_none() {
        put(&mut p, [x + 2, y - 1, z], Some(rock));
    }
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:wet_sponge","count":1}])).unwrap();
    p.input.advance();
    let event = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    assert_eq!(p.block_name([x + 2, y, z]).unwrap().name(), "sponge");
}

#[test]
fn renewable_sources_refill_a_bucket_gap_and_respect_support() {
    use crate::flow::tests::tick;
    let mut p = Play::new(42, false);
    let world = "local:save:springs";
    assert!(p.bind_world(world));
    let [x, y, z] = platform(&mut p);
    let rock = p.materials.initial[&p.game.layers.base];
    let water = p.materials.liquid;
    let at = [x + 2, y, z];
    // Aim over the rim of the three-cell channel.
    for dz in -1..=1 {
        for dx in [1, 3] {
            put(&mut p, [x + dx, y, z + dz], Some(rock));
        }
        put(&mut p, [x + 2, y - 1, z + dz], Some(rock));
    }
    for dz in [-2, 2] {
        put(&mut p, [x + 2, y, z + dz], Some(rock));
    }
    let level = |p: &Play| {
        p.sim.cycles[&p.instance]
            .water
            .iter()
            .find(|v| v.0 == at)
            .map(|v| v.1)
    };
    put(&mut p, [x + 2, y, z - 1], Some(water));
    tick(&mut p, 36);
    assert_eq!(level(&p), Some(7));
    put(&mut p, [x + 2, y, z - 1], None);
    tick(&mut p, 144);
    assert!(p.sim.cycles[&p.instance].water.is_empty());
    put(&mut p, [x + 2, y - 1, z], None);
    for dz in [-1, 1] {
        put(&mut p, [x + 2, y, z + dz], Some(water));
    }
    tick(&mut p, 24);
    assert_eq!(level(&p), Some(7));
    put(&mut p, [x + 2, y - 1, z], Some(rock));
    tick(&mut p, 12);
    assert_eq!(level(&p), Some(8));
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:bucket","count":1}])).unwrap();
    assert_eq!(
        p.command(
            p.epoch(),
            r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.32}"#
        ),
        "ok"
    );
    assert_eq!(
        p.items.backpack[0].as_ref().unwrap().item.name(),
        "water_bucket"
    );
    assert!(p.block_name(at).is_none());
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(world));
    tick(&mut q, 24);
    assert_eq!(level(&q), Some(8));
}

#[test]
fn renewable_brine_crosses_a_seam_and_preserves_thin_cells_on_reload() {
    use crate::flow::tests::tick;
    let mut selection = brick_pack(false, "cube", &[json!({})]);
    let root = &mut selection["packages"][0]["game"];
    let mut game: Value = serde_json::from_str(root.as_str().unwrap()).unwrap();
    game["fluid"]["renewable"] = json!(true);
    game["fluid"]["volume"] = json!(5);
    *root = json!(game.to_string());
    let open = || Play::open(42, false, &selection.to_string()).unwrap();
    let mut p = open();
    assert!(p.bind_world("local:save:brine"));
    let [x, y, z] = platform(&mut p);
    let edge = x.div_euclid(16) * 16 + 15;
    let base = p.materials.initial[&p.game.layers.base];
    let brine = p.materials.liquid;
    for i in 0..=2 {
        put(&mut p, [edge + i, y - 1, z], Some(base));
    }
    put(&mut p, [edge, y, z], Some(brine));
    tick(&mut p, 12);
    let mut q = reload(&mut p, open());
    tick(&mut q, 12);
    assert_eq!(
        q.block_name([edge + 1, y, z]).unwrap().as_str(),
        "shoal:block:brine"
    );
    for (i, n) in [(0, 5), (1, 4), (2, 3)] {
        assert!(
            q.sim.cycles[&q.instance]
                .water
                .contains(&([edge + i, y, z], n))
        );
    }
}
