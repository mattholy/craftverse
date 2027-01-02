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
