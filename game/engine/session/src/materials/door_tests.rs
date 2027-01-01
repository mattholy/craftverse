use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload, tick};
use serde_json::{Value, json};

const WORLD: &str = "local:save:doors";

fn use_at(p: &mut Play, yaw: f32, pitch: f32) -> String {
    let cmd = json!({"verb":"use","yaw":yaw,"pitch":pitch,"slot":0});
    p.command(p.epoch(), &cmd.to_string())
}

fn edit(p: &mut Play, pitch: f32, place: bool) -> String {
    p.input.advance();
    let event = p.request_edit(0., pitch, place, "0").unwrap();
    let result = p.commit_edit(&event);
    assert_eq!(p.commit_edit(&event), "stale");
    result
}

fn hold(p: &mut Play, id: &str) {
    p.items.backpack = serde_json::from_value(json!([{"item":id,"count":1}])).unwrap();
}

#[test]
fn door_addon_and_standalone_cross_section_reload_and_break_once() {
    let def: Value = serde_json::from_str(include_str!(
        "../../../../content/data/blocks/oak_door.json"
    ))
    .unwrap();
    let states: Vec<_> = def["definition"]["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["properties"].clone())
        .collect();
    for (addon, id) in [(true, "bay:item:brick"), (false, "shoal:item:salt_brick")] {
        let bad = brick_pack(addon, "door", &states[..63]);
        assert!(Play::open(42, false, &bad.to_string()).is_none());
        let mut pack = brick_pack(addon, "door", &states);
        if !addon {
            let root = &mut pack["packages"][0]["game"];
            let mut game: Value = serde_json::from_str(root.as_str().unwrap()).unwrap();
            game.as_object_mut().unwrap().remove("circuit");
            *root = json!(game.to_string());
        }
        let data = pack.to_string();
        let open = || Play::open(42, false, &data).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let y = (y.div_euclid(SIDE) + 1) * SIDE - 1;
        let lower = Block([x + 2, y, z]);
        let upper = Block([x + 2, y + 1, z]);
        assert_ne!(upper.split().0, lower.split().0);
        p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
        let floor = p.materials.initial[&p.game.layers.base];
        for i in [0, 2] {
            put(&mut p, [x + i, y - 1, z], Some(floor));
        }
        hold(&mut p, id);
        put(&mut p, upper.0, Some(floor));
        assert_eq!(edit(&mut p, -0.68, true), "rejected");
        assert!(p.world.get(lower).unwrap().is_none() && p.items.backpack[0].is_some());
        put(&mut p, upper.0, None);
        assert_eq!(edit(&mut p, -0.68, true), "ok");
        assert!(p.items.backpack[0].is_none());
        assert_eq!(p.pick(0., 0.).unwrap().block, upper);
        p.set_permissions(Permissions {
            use_items: false,
            ..Permissions::LOCAL
        });
        assert_eq!(use_at(&mut p, 0., 0.), "rejected");
        p.set_permissions(Permissions::LOCAL);
        assert_eq!(use_at(&mut p, 0., 0.), "ok");
        let mut q = reload(&mut p, open());
        assert!(q.bind_world(WORLD));
        let pair = q.door_pair(lower).unwrap();
        for (at, v) in pair {
            assert_eq!(q.port_at(at).is_some(), addon);
            assert_eq!(
                q.materials.entries[v.id.index() as usize].state.properties["open"],
                "true"
            );
        }
        assert!(q.pick(0., 0.).is_none_or(|h| h.block != upper));
        assert_eq!(use_at(&mut q, -0.18, -0.51), "ok");
        assert_eq!(edit(&mut q, if addon { 0. } else { -0.51 }, false), "ok");
        for at in [lower, upper] {
            assert!(q.world.get(at).unwrap().is_none() && q.port_at(at).is_none());
        }
        let drops = &q.sim.drops[&q.instance];
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].stack.item.as_str(), id);
    }
}

#[test]
fn door_support_break_retires_both_ports_and_drops_one_door() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let base = [x + 2, y - 1, z];
    let plank = p.materials.initial["craftverse:block:oak_planks"];
    put(&mut p, base, Some(plank));
    put(&mut p, [x + 1, y - 1, z], None);
    hold(&mut p, "craftverse:item:oak_door");
    assert_eq!(edit(&mut p, -0.68, true), "ok");
    // The same save also loses a complete pair when fire burns its support.
    let mut burned = reload(&mut p, Play::new(42, false));
    burned.remove_with_attachments(&[Block(base)]).unwrap();
    for h in 0..=1 {
        let at = Block([x + 2, y + h, z]);
        assert!(burned.world.get(at).unwrap().is_none() && burned.port_at(at).is_none());
    }
    let released = &burned.sim.drops[&burned.instance];
    assert_eq!(released.len(), 1);
    assert_eq!(released[0].stack.item.name(), "oak_door");
    assert_eq!(p.pick(0., -0.88).unwrap().block, Block(base));
    for _ in 1..180 {
        assert_eq!(edit(&mut p, -0.88, false), "working");
    }
    assert_eq!(edit(&mut p, -0.88, false), "ok");
    for h in -1..=1 {
        let at = Block([x + 2, y + h, z]);
        assert!(p.world.get(at).unwrap().is_none() && p.port_at(at).is_none());
    }
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 2);
    for item in ["oak_planks", "oak_door"] {
        assert_eq!(
            drops.iter().filter(|d| d.stack.item.name() == item).count(),
            1
        );
    }
}

#[test]
fn door_iron_requires_power_and_copper_can_override_upper_input() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let lever = p.materials.initial["craftverse:block:lever"];
    let floor = p.materials.initial[&p.game.layers.base];
    for (dz, name) in [(0, "iron_door"), (1, "waxed_copper_door")] {
        p.actor.body = p.game.actor.body(Block([x, y, z + dz])).unwrap();
        put(&mut p, [x + 2, y - 1, z + dz], Some(floor));
        hold(&mut p, &format!("craftverse:item:{name}"));
        assert_eq!(edit(&mut p, -0.68, true), "ok");
        let lower = Block([x + 2, y, z + dz]);
        let state = |p: &Play| {
            let pair = p.door_pair(lower).unwrap();
            let props = &p.materials.entries[pair[0].1.id.index() as usize]
                .state
                .properties;
            (
                props["open"] == "true",
                props["powered"] == "true",
                props["hinge"] == "right",
            )
        };
        if dz == 0 {
            assert_eq!(use_at(&mut p, 0., 0.), "rejected");
        }
        assert_eq!(state(&p), (false, false, dz == 1));
        let switch = Block([x + 3, y + 1, z + dz]);
        put(&mut p, switch.0, Some(lever));
        p.track_port(switch, Some(p.voxel(lever)));
        let before = p.actor.body;
        p.actor.body = p.game.actor.body(Block([x + 5, y, z + dz])).unwrap();
        assert_eq!(use_at(&mut p, std::f32::consts::PI, -0.12), "ok");
        p.actor.body = before;
        tick(&mut p, 1);
        assert_eq!(state(&p), (true, true, dz == 1));
        if dz == 1 {
            assert_eq!(use_at(&mut p, 0.18, 0.), "ok");
            tick(&mut p, 2);
            assert_eq!(state(&p), (false, true, true));
        }
        put(&mut p, switch.0, None);
        p.track_port(switch, None);
        tick(&mut p, 1);
        assert_eq!(state(&p), (false, false, dz == 1));
    }
}
