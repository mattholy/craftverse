use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload, tick};
use serde_json::{Value, json};

#[test]
fn ice_break_requires_support_to_leave_water_and_never_drops_snow() {
    let mut p = Play::new(42, false);
    let save = "local:save:ice";
    assert!(p.bind_world(save));
    let [x, y, z] = platform(&mut p);
    let at = [x + 2, y, z];
    let base = [x + 2, y - 1, z];
    let floor = p.materials.initial["craftverse:block:cobblestone"];
    p.items.backpack = vec![None];
    for (name, steps, support) in [
        ("blue_ice", 252, true),
        ("packed_ice", 45, true),
        ("ice", 45, false),
        ("ice", 45, true),
    ] {
        put(&mut p, base, support.then_some(floor));
        let id = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        put(&mut p, at, Some(id));
        for i in 1..=steps {
            p.input.advance();
            let e = p.request_edit(0., -0.51, false, "0").unwrap();
            assert_eq!(
                p.commit_edit(&e),
                if i < steps { "working" } else { "ok" },
                "{name} {i}"
            );
        }
        assert!(p.sim.drops.is_empty() && p.items.backpack.iter().all(Option::is_none));
        assert_eq!(
            p.block_name(at).map(|id| id.name()),
            (name == "ice" && support).then_some("water")
        );
    }
    let q = reload(&mut p, Play::new(42, false));
    assert_eq!(q.block_name(at).unwrap().name(), "water");
    assert!(q.sim.cycles[&q.instance].water.contains(&(at, 8)));
}

#[test]
fn ice_light_melting_and_ground_traction_follow_material_rules() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:skating"));
    let [x, y, z] = platform(&mut p);
    let mut speeds = Vec::new();
    for name in ["stone", "ice", "packed_ice", "blue_ice"] {
        let index = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        put(&mut p, [x, y - 1, z], Some(index));
        p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
        p.grounded = true;
        p.velocity = Velocity::from_speed([4., 0., 0.]);
        p.step(0., 0., 0., false, false, false);
        speeds.push(p.velocity.speed()[0]);
    }
    assert!(
        speeds[0] == 0. && speeds[1] > 0. && speeds[1] == speeds[2] && speeds[3] > speeds[2],
        "{speeds:?}"
    );
    let lamp = p.materials.initial["craftverse:block:glowstone"];
    let wall = p.materials.initial["craftverse:block:stone"];
    for (dx, name) in [(1, "ice"), (2, "packed_ice"), (3, "blue_ice")] {
        let index = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        put(&mut p, [x + dx, y, z], Some(index));
        put(&mut p, [x + dx, y + 1, z], Some(lamp));
    }
    for at in [[x, y, z], [x + 1, y, z - 1], [x + 1, y, z + 1]] {
        put(&mut p, at, Some(wall));
    }
    p.actor.body = p.game.actor.body(Block([x - 1, y, z])).unwrap();
    tick(&mut p, 810);
    for (dx, name) in [(1, "water"), (2, "packed_ice"), (3, "blue_ice")] {
        assert_eq!(p.block_name([x + dx, y, z]).unwrap().name(), name);
    }
}

#[test]
fn ice_addons_and_independent_packs_validate_and_thaw_into_the_root_liquid() {
    for (addon, src) in [(true, "bay:block:brick"), (false, "shoal:block:crust")] {
        let mut s = brick_pack(addon, "cube", &[json!({})]);
        if !addon {
            let files = &mut s["packages"][0]["files"];
            let mut frost: Value =
                serde_json::from_str(files["data/blocks/crust.json"].as_str().unwrap()).unwrap();
            frost["definition"]["queue"] = json!("translucent");
            files["data/blocks/crust.json"] = json!(frost.to_string());
            frost["id"] = json!("shoal:block:lamp");
            frost["definition"]["states"][0]["brightness"] = json!(15);
            files["data/blocks/lamp.json"] = json!(frost.to_string());
        }
        let path = "data/workshop.json";
        let mut book: Value =
            serde_json::from_str(s["packages"][0]["files"][path].as_str().unwrap()).unwrap();
        let mut open = |traction: u16, min: u8| {
            book["gathering"]["reactions"] =
                json!([{"block":src,"traction":traction,"melt":min,"thaw":true}]);
            s["packages"][0]["files"][path] = json!(book.to_string());
            Play::open(42, false, &s.to_string())
        };
        assert!(open(0, 1).is_none());
        assert!(open(50, 16).is_none());
        let mut p = open(50, 1).unwrap();
        assert!(p.bind_world("local:save:thaw"));
        let [x, y, z] = platform(&mut p);
        let at = [x + 2, y, z];
        let ice = p.materials.initial[src];
        let lamp = p.materials.initial[if addon {
            "craftverse:block:glowstone"
        } else {
            "shoal:block:lamp"
        }];
        put(&mut p, at, Some(ice));
        // Shoal uses crust as the platform too. Enclose the sample in a
        // non-melting basin so its finite brine cannot drain out of the test.
        for pos in crate::flow::around(at) {
            put(&mut p, pos, Some(lamp));
        }
        assert!(p.light.get(Block(at)).unwrap().local > 0);
        tick(&mut p, 810);
        assert_eq!(p.block_name(at), Some(&p.game.layers.liquid), "{src}");
        let q = reload(&mut p, open(50, 1).unwrap());
        assert_eq!(q.block_name(at), Some(&q.game.layers.liquid));
    }
}

#[test]
fn powder_snow_rules_work_with_pack_owned_boots_and_survive_reopening() {
    for (addon, ns, root) in [(true, "bay", "craftverse"), (false, "shoal", "shoal")] {
        let mut selection = brick_pack(addon, "cube", &[json!({})]);
        let files = &mut selection["packages"][0]["files"];
        let frost = format!("{ns}:block:drift");
        let boots = format!("{ns}:item:shoes");
        let drift = json!({"id":frost,"name":"Drift","definition":{
            "model":"cube","collision":"empty","queue":"opaque","initial":{},
            "color":[180,190,210],"states":[{"properties":{},"brightness":0}]}});
        files["data/blocks/drift.json"] = json!(drift.to_string());
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        book["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":boots,"limit":1}));
        if book["equipment"].is_null() {
            book["equipment"] = json!([]);
        }
        book["equipment"]
            .as_array_mut()
            .unwrap()
            .push(json!({"item":boots,"slot":"feet",
            "attribute":format!("{root}:attribute:heart"),"insulated":true}));
        let mut open = |delay| {
            book["gathering"]["reactions"] = json!([{"block":frost,"freeze":{"delay":delay,"interval":15,"damage":2,"dragMilli":2000}}]);
            selection["packages"][0]["files"][path] = json!(book.to_string());
            Play::open(42, false, &selection.to_string())
        };
        assert!(open(0).is_none());
        let mut p = open(15).unwrap();
        assert!(p.bind_world("local:save:drift"));
        let [x, y, z] = platform(&mut p);
        let drift = p.materials.initial[&*frost];
        // Record the support as well as the powder in the player journal.
        let base = p.materials.initial[if addon {
            "bay:block:brick"
        } else {
            "shoal:block:salt_brick"
        }];
        put(&mut p, [x, y - 1, z], Some(base));
        put(&mut p, [x, y, z], Some(drift));
        let top = Block([x, y + 1, z]);
        p.actor.body = p.game.actor.body(top).unwrap();
        p.items.backpack = serde_json::from_value(json!([{"item":boots,"count":1}])).unwrap();
        assert!(p.inventory_action(r#"{"equip":0}"#));
        let mut q = reload(&mut p, open(15).unwrap());
        assert!(q.bind_world("local:save:drift"));
        let health = |p: &Play| {
            p.items.workshop.life.as_ref().unwrap().view(&p.rules)["health"][0]
                .as_u64()
                .unwrap()
        };
        let before = health(&q);
        for _ in 0..60 {
            q.step(0., 0., 0., false, false, false);
        }
        assert_eq!(q.actor.body.origin().0, top);
        assert_eq!(health(&q), before);
        assert!(q.inventory_action(r#""unequip""#));
        for _ in 0..32 {
            q.step(0., 0., 0., false, false, false);
        }
        assert_eq!(q.actor.body.origin().0, Block([x, y, z]));
        assert!(health(&q) < before);
    }
}

fn age(p: &Play, pos: [i64; 3]) -> u8 {
    let cell = p.world.get(Block(pos)).unwrap().unwrap();
    p.materials.entries[cell.id.index() as usize]
        .state
        .properties["age"]
        .parse()
        .unwrap()
}

#[test]
fn brittle_ice_tracks_contact_and_keeps_its_cooldown_on_reload() {
    let mut p = Play::new(42, false);
    let world = "local:save:brittle";
    assert!(p.bind_world(world));
    let [x, y, z] = platform(&mut p);
    let at = [x + 2, y, z];
    let side = [x + 2, y, z + 1];
    let blue = p.materials.initial["craftverse:block:blue_ice"];
    put(&mut p, side, Some(blue));
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:water_bucket","count":1}])).unwrap();
    let event = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    assert_eq!(p.items.backpack[0].as_ref().unwrap().item.name(), "bucket");
    assert_eq!(p.block_name(at).unwrap().name(), "brittle_ice");
    assert_eq!(p.block_name(side).unwrap().name(), "blue_ice");
    assert!(p.sim.cycles[&p.instance].water.is_empty());
    assert_eq!(age(&p, at), 0);
    let neighbour = [x + 3, y, z];
    let ice = p.materials.initial["craftverse:block:brittle_ice"];
    put(&mut p, neighbour, Some(ice));
    p.actor.body = p.game.actor.body(Block([x + 2, y + 1, z])).unwrap();
    let walk = |p: &mut Play, n| {
        for _ in 0..n {
            p.step(0., 0., 0., false, false, false);
        }
    };
    walk(&mut p, 1);
    assert_eq!(age(&p, at), 1);
    p.press_surface([x + 2, y + 1, z], 0);
    assert_eq!(age(&p, at), 1);
    walk(&mut p, 36);
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(world));
    walk(&mut q, 35);
    assert_eq!(age(&q, at), 1);
    walk(&mut q, 1);
    assert_eq!(age(&q, at), 2);
    let body = q.actor.body;
    q.actor.body = q.game.actor.body(Block([x + 2, y + 1, z + 1])).unwrap();
    walk(&mut q, 90);
    assert_eq!(age(&q, at), 2);
    q.actor.body = body;
    walk(&mut q, 1);
    assert_eq!(age(&q, at), 3);
    walk(&mut q, 72);
    assert!(q.block_name(at).is_none());
    assert!(q.sim.cycles[&q.instance].pressure.is_empty());
    assert_eq!(age(&q, neighbour), 1);
}

#[test]
fn brittle_ice_horizontal_only_flow_can_freeze_across_chunk_edges() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:edge"));
    let [x, y, z] = platform(&mut p);
    let edge = x.div_euclid(16) * 16 + 15;
    p.actor.body = p.game.actor.body(Block([edge - 2, y, z])).unwrap();
    let rock = p.materials.initial[&p.game.layers.base];
    let water = p.materials.liquid;
    put(&mut p, [edge, y - 1, z], Some(rock));
    put(&mut p, [edge + 1, y, z], Some(water));
    put(&mut p, [edge, y + 1, z], Some(water));
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:blue_ice","count":1}])).unwrap();
    let event = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    assert_eq!(
        p.block_name([edge + 1, y, z]).unwrap().name(),
        "brittle_ice"
    );
    assert_eq!(p.block_name([edge, y + 1, z]).unwrap().name(), "water");
    put(&mut p, [edge + 1, y, z], None);
    put(&mut p, [edge, y + 1, z], None);
    put(&mut p, [edge + 2, y - 1, z], Some(rock));
    put(&mut p, [edge + 2, y, z], Some(water));
    tick(&mut p, 12);
    assert_eq!(
        p.block_name([edge + 1, y, z]).unwrap().name(),
        "brittle_ice"
    );
    assert!(
        !p.sim.cycles[&p.instance]
            .water
            .iter()
            .any(|v| v.0 == [edge + 1, y, z])
    );
}

#[test]
fn brittle_ice_packs_validate_ages_and_use_their_own_contact_results() {
    for (addon, ns, name) in [(true, "bay", "brick"), (false, "shoal", "crust")] {
        let mut s = brick_pack(addon, "cube", &[json!({})]);
        let files = &mut s["packages"][0]["files"];
        let target = format!("{ns}:block:shell");
        let base = format!("{ns}:block:{name}");
        let mut shell: Value =
            serde_json::from_str(files[format!("data/blocks/{name}.json")].as_str().unwrap())
                .unwrap();
        shell["id"] = json!(target);
        shell["definition"]["initial"] = json!({"age":"0"});
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        let mut open = |n, delay, result: &str| {
            shell["definition"]["states"] = json!(
                (0..n)
                    .map(|i: i32| json!({"properties":{"age":i.to_string()},"brightness":0}))
                    .collect::<Vec<_>>()
            );
            book["gathering"]["reactions"] = json!([{"block":base,"sideFreeze":result},{"block":target,"cracking":{"interval":delay,"colors":[[1,2,3],[4,5,6],[7,8,9]]}}]);
            let files = &mut s["packages"][0]["files"];
            files[path] = json!(book.to_string());
            files["data/blocks/shell.json"] = json!(shell.to_string());
            Play::open(42, false, &s.to_string())
        };
        assert!(open(3, 5, &target).is_none());
        assert!(open(4, 0, &target).is_none());
        assert!(open(4, 5, "craftverse:block:brittle_ice").is_none());
        let mut p = open(4, 5, &target).unwrap();
        assert!(p.bind_world("local:save:shell"));
        let [x, y, z] = platform(&mut p);
        let water = p.materials.liquid;
        let base = p.materials.initial[&*base];
        let at = [x + 2, y, z];
        put(&mut p, [x + 3, y, z], Some(base));
        put(&mut p, [x + 2, y + 1, z], Some(water));
        tick(&mut p, 12);
        assert_eq!(p.block_name(at).unwrap().as_str(), target);
        p.actor.body = p.game.actor.body(Block([x + 2, y + 1, z])).unwrap();
        p.step(0., 0., 0., false, false, false);
        assert_eq!(age(&p, at), 1);
        let q = reload(&mut p, open(4, 5, &target).unwrap());
        assert_eq!(age(&q, at), 1);
    }
}

#[test]
fn frosted_ice_boots_freeze_exposed_sources_and_resume_timed_thaw_in_both_packs() {
    for (addon, ns, root, target, lamp) in [
        (
            true,
            "bay",
            "craftverse",
            "craftverse:block:frosted_ice",
            "craftverse:block:glowstone",
        ),
        (
            false,
            "shoal",
            "shoal",
            "shoal:block:rime",
            "shoal:block:lamp",
        ),
    ] {
        let mut selection = brick_pack(addon, "cube", &[json!({})]);
        let files = &mut selection["packages"][0]["files"];
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        let boots = format!("{ns}:item:walker");
        if !addon {
            let mut block: Value =
                serde_json::from_str(files["data/blocks/crust.json"].as_str().unwrap()).unwrap();
            block["id"] = json!(lamp);
            block["definition"]["states"][0]["brightness"] = json!(15);
            files["data/blocks/lamp.json"] = json!(block.to_string());
            block["id"] = json!(target);
            block["definition"]["queue"] = json!("translucent");
            block["definition"]["initial"] = json!({"age":"0"});
            block["definition"]["states"] = json!(
                (0..4)
                    .map(|age| json!({"properties":{"age":age.to_string()},"brightness":0}))
                    .collect::<Vec<_>>()
            );
            files["data/blocks/rime.json"] = json!(block.to_string());
            book["gathering"]["reactions"] = json!([{"block":target,"thaw":true,"melt":12,
                "cracking":{"interval":90,"colors":[[1,2,3],[4,5,6],[7,8,9]]}}]);
        }
        book["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":boots,"limit":1}));
        if book["equipment"].is_null() {
            book["equipment"] = json!([]);
        }
        let mut open = |slot: &str, radius, block: &str| {
            let mut configured = book.clone();
            configured["equipment"].as_array_mut().unwrap().push(json!({"item":boots,"slot":slot,
                "attribute":format!("{root}:attribute:heart"),"frostWalk":{"block":block,"radius":radius}}));
            selection["packages"][0]["files"][path] = json!(configured.to_string());
            Play::open(42, false, &selection.to_string())
        };
        assert!(open("head", 2, target).is_none());
        assert!(open("feet", 5, target).is_none());
        assert!(open("feet", 2, lamp).is_none());
        let mut p = open("feet", 2, target).unwrap();
        assert!(p.bind_world("local:save:walk"));
        let [x, y, z] = platform(&mut p);
        let base = p.materials.initial[if addon {
            "bay:block:brick"
        } else {
            "shoal:block:salt_brick"
        }];
        let water = p.materials.liquid;
        let light = p.materials.initial[lamp];
        let at = [x + 1, y - 1, z];
        let covered = [x - 1, y - 1, z];
        for pos in [at, covered] {
            for wall in &crate::flow::around(pos)[..5] {
                if p.world.get(Block(*wall)).unwrap() != Some(p.voxel(base)) {
                    put(&mut p, *wall, Some(base));
                }
            }
            put(&mut p, pos, Some(water));
        }
        put(&mut p, [x - 1, y, z], Some(base));
        p.items.backpack = serde_json::from_value(json!([{"item":boots,"count":1}])).unwrap();
        assert!(p.inventory_action(r#"{"equip":0}"#));
        p.step(0., 0., 0., false, false, false);
        assert_eq!(p.block_name(at), Some(&p.game.layers.liquid));
        p.step(0., 0., 100., false, false, false);
        assert_eq!(p.block_name(at).unwrap().as_str(), target);
        assert_eq!(p.block_name(covered), Some(&p.game.layers.liquid));
        assert!(!p.sim.cycles[&p.instance].water.iter().any(|v| v.0 == at));
        p.press_surface([x + 1, y, z], 0);
        assert_eq!(age(&p, at), 0);
        put(&mut p, [x + 2, y - 1, z], Some(light));
        let interval = |p: &Play| {
            let (pos, delay) = p.sim.cycles[&p.instance].frost[0];
            assert_eq!(pos, at);
            assert!(if addon {
                (60..=120).contains(&delay)
            } else {
                delay == 90
            });
            usize::from(delay)
        };
        let first = interval(&p);
        tick(&mut p, first);
        assert_eq!(age(&p, at), 1);
        let second = interval(&p);
        tick(&mut p, 30);
        let mut q = reload(&mut p, open("feet", 2, target).unwrap());
        tick(&mut q, second - 31);
        assert_eq!(age(&q, at), 1);
        tick(&mut q, 1);
        assert_eq!(age(&q, at), 2);
        let third = interval(&q);
        tick(&mut q, third);
        assert_eq!(age(&q, at), 3);
        let last = interval(&q);
        tick(&mut q, last);
        assert_eq!(q.block_name(at), Some(&q.game.layers.liquid));
        assert!(q.sim.cycles[&q.instance].frost.is_empty());
    }
}

#[test]
fn nether_ice_evaporates_after_light_or_breaking_and_frost_waits_in_darkness() {
    let mut p = Play::new(2027, false);
    assert!(p.bind_world("local:save:thaw"));
    while p.stream() {}
    assert_eq!(
        p.command(p.epoch(), r#"{"travel":"craftverse:world:nether"}"#),
        "ok"
    );
    while p.stream() {}
    let Block([x, y, z]) = p.actor.body.origin().0;
    let at = [x + 2, y, z];
    let frost = p.materials.initial["craftverse:block:frosted_ice"];
    let ice = p.materials.initial["craftverse:block:ice"];
    let stone = p.materials.initial["craftverse:block:stone"];
    let lamp = p.materials.initial["craftverse:block:glowstone"];
    for dx in 0..=3 {
        for dy in 0..=1 {
            let pos = [x + dx, y + dy, z];
            if p.block_name(pos).is_some() {
                put(&mut p, pos, None);
            }
        }
    }
    if p.block_name([x + 2, y - 1, z]).is_none() {
        put(&mut p, [x + 2, y - 1, z], Some(stone));
    }
    p.items.backpack = vec![None];
    for id in [ice, frost] {
        put(&mut p, at, Some(id));
        for n in 1..=45 {
            p.input.advance();
            let event = p.request_edit(0., -0.51, false, "0").unwrap();
            assert_eq!(
                p.commit_edit(&event),
                if n == 45 { "ok" } else { "working" }
            );
        }
        assert!(p.block_name(at).is_none() && p.sim.drops.is_empty());
    }
    put(&mut p, at, Some(frost));
    tick(&mut p, 180);
    assert_eq!(age(&p, at), 0);
    put(&mut p, [x + 3, y, z], Some(ice));
    put(&mut p, [x + 2, y + 1, z], Some(lamp));
    tick(&mut p, 810);
    assert!(p.block_name(at).is_none() && p.block_name([x + 3, y, z]).is_none());
    assert!(p.sim.cycles[&p.instance].frost.is_empty());
    assert!(!p.sim.cycles[&p.instance].water.iter().any(|v| v.0 == at));
}
