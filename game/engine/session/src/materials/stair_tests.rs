use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload};
use craftverse_engine::coords::SIDE;
use serde_json::json;
use std::f32::consts::{FRAC_PI_2, PI};

const WORLD: &str = "local:save:stairs";

fn edit(p: &mut Play, yaw: f32, pitch: f32, place: bool, slot: &str) -> String {
    p.input.advance();
    let event = p.request_edit(yaw, pitch, place, slot).unwrap();
    let result = p.commit_edit(&event);
    assert_eq!(p.commit_edit(&event), "stale");
    result
}

fn resolved(p: &Play, at: Block) -> u32 {
    let v = p.world.get(at).unwrap().unwrap();
    let parts = |solid| {
        p.shapes
            .resolve(at, v, solid, |b| p.world.get(b).ok().flatten())
    };
    assert_eq!(parts(true), parts(false));
    parts(true)
        .boxes()
        .iter()
        .map(|b| (0..3).map(|i| u32::from(b[i + 3] - b[i])).product::<u32>())
        .sum()
}

#[test]
fn all_stairs_place_and_drop_in_eight_orientations() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let floor = p.voxel(p.materials.initial[&p.game.layers.base]);
    let directions = [
        (-FRAC_PI_2, 0, -2),
        (0., 2, 0),
        (FRAC_PI_2, 0, 2),
        (PI, -2, 0),
    ];
    for (_, dx, dz) in directions {
        for h in [-1, 2] {
            p.world
                .set(Block([x + dx, y + h, z + dz]), Some(floor))
                .unwrap();
        }
    }
    let ids = p
        .materials
        .build
        .iter()
        .filter(|(id, _)| id.name().ends_with("_stairs"))
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 102);
    for id in ids {
        p.items.backpack = serde_json::from_value(json!([{"item":id,"count":8},null])).unwrap();
        let tool = if id.name() == "snow_brick_stairs" {
            "spade"
        } else {
            "pick"
        };
        for (d, (yaw, dx, dz)) in directions.into_iter().enumerate() {
            for (top, pitch) in [(false, -0.68), (true, 0.18)] {
                let at = Block([x + dx, y + i64::from(top), z + dz]);
                assert_eq!(edit(&mut p, yaw, pitch, true, "0"), "ok", "{id:?}");
                let v = p.world.get(at).unwrap().unwrap();
                assert_eq!(p.shapes.shape(v), Shape::Stairs(d as u8, top));
                assert_eq!(p.pick(yaw, pitch).unwrap().block, at);
                assert_eq!(resolved(&p, at), 3072);
                p.items.backpack[1] = serde_json::from_value(json!({
                    "item":format!("craftverse:item:{tool}"),"count":1,"durability":1
                }))
                .unwrap();
                for _ in 0..180 {
                    let result = edit(&mut p, yaw, pitch, false, "1");
                    if result == "ok" {
                        break;
                    }
                    assert_eq!(result, "working", "{id:?}");
                    assert!(p.sim.drops.is_empty());
                }
                assert!(p.world.get(at).unwrap().is_none(), "{id:?}");
                assert!(p.items.backpack[1].is_none());
                let drops = p.sim.drops.remove(&p.instance).unwrap();
                assert_eq!(drops.len(), 1);
                assert_eq!(drops[0].stack.item, id);
                assert_eq!(drops[0].stack.count.get(), 1);
                assert_eq!(drops[0].at, at.0);
            }
        }
        assert!(p.items.backpack.iter().all(Option::is_none));
    }
}

#[test]
fn stair_states_preserve_facing_and_half_across_regions() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let states = p
        .materials
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.state.id.name().ends_with("_stairs"))
        .map(|(i, e)| (i, e.state.clone()))
        .collect::<Vec<_>>();
    assert_eq!(states.len(), 816);
    let mut placed = Vec::new();
    for (n, (i, state)) in states.into_iter().enumerate() {
        let n = n as i64;
        let at = Block([x + n % 24 - 12, y + 3 + n / 576, z + n / 24 % 24 - 12]);
        put(&mut p, at.0, Some(i));
        placed.push((at, state));
    }
    let q = reload(&mut p, Play::new(42, false));
    for (at, state) in placed {
        let v = q.world.get(at).unwrap().unwrap();
        assert_eq!(q.materials.entries[v.id.index() as usize].state, state);
        assert_eq!(resolved(&q, at), resolved(&p, at));
    }
}

#[test]
fn addon_and_standalone_stairs_turn_across_a_seam_and_straighten_on_removal() {
    let states: Vec<_> = ["north", "south", "east", "west"]
        .into_iter()
        .flat_map(|f| ["bottom", "top"].map(|h| json!({"facing":f,"half":h})))
        .collect();
    for (addon, id) in [(true, "bay:item:brick"), (false, "shoal:item:salt_brick")] {
        let invalid = brick_pack(addon, "stairs", &states[..7]);
        assert!(Play::open(42, false, &invalid.to_string()).is_none());
        let selection = brick_pack(addon, "stairs", &states).to_string();
        let open = || Play::open(42, false, &selection).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let seam = (x.div_euclid(SIDE) + 1) * SIDE;
        let a = Block([seam - 1, y, z]);
        let b = Block([seam, y, z]);
        let floor = p.materials.initial[&p.game.layers.base];
        put(&mut p, [seam - 1, y - 1, z], Some(floor));
        put(&mut p, [seam, y - 1, z], Some(floor));
        p.actor.body = p.game.actor.body(Block([seam - 3, y, z])).unwrap();
        p.items.backpack = serde_json::from_value(json!([{"item":id,"count":2}])).unwrap();
        assert_eq!(edit(&mut p, 0., -0.68, true, "0"), "ok");
        assert_eq!(resolved(&p, a), 3072);
        p.actor.body = p.game.actor.body(Block([seam, y, z - 2])).unwrap();
        assert_eq!(edit(&mut p, FRAC_PI_2, -0.68, true, "0"), "ok");
        assert_eq!(resolved(&p, a), 2560);
        assert_eq!(resolved(&p, b), 3072);
        let mut q = reload(&mut p, open());
        assert!(q.bind_world(WORLD));
        assert_eq!(resolved(&q, a), 2560);
        assert_eq!(edit(&mut q, FRAC_PI_2, -0.68, false, "0"), "ok");
        assert!(q.world.get(b).unwrap().is_none());
        assert_eq!(resolved(&q, a), 3072);
        let drops = &q.sim.drops[&q.instance];
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].stack.item.as_str(), id);
        assert_eq!(drops[0].stack.count.get(), 1);
    }
}

#[test]
fn wall_height_selects_the_half_and_an_underleveled_pick_cannot_harvest_copper_stairs() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let floor = p.voxel(p.materials.initial[&p.game.layers.base]);
    p.world.set(Block([x + 2, y + 1, z]), Some(floor)).unwrap();
    p.items.backpack = serde_json::from_value(json!([
        {"item":"craftverse:item:cut_copper_stairs","count":2},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":1},
        {"item":"craftverse:item:pick","count":1,"durability":1}
    ]))
    .unwrap();
    let at = Block([x + 1, y + 1, z]);
    for (pitch, top, tool, steps) in [(-0.2, false, "1", 450), (0., true, "2", 69)] {
        assert_eq!(edit(&mut p, 0., pitch, true, "0"), "ok");
        let v = p.world.get(at).unwrap().unwrap();
        assert_eq!(p.shapes.shape(v), Shape::Stairs(1, top));
        assert_eq!(p.pick(0., pitch).unwrap().block, at);
        for _ in 1..steps {
            assert_eq!(edit(&mut p, 0., pitch, false, tool), "working");
        }
        assert_eq!(edit(&mut p, 0., pitch, false, tool), "ok");
        assert!(p.world.get(at).unwrap().is_none());
        if !top {
            assert!(p.sim.drops.is_empty());
        }
    }
    assert!(p.items.backpack.iter().all(Option::is_none));
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.item.name(), "cut_copper_stairs");
}

#[test]
fn mixed_stairs_prefer_the_outer_turn_and_ignore_opposite_halves() {
    let mut p = Play::new(42, false);
    let [x, y, z] = platform(&mut p);
    let index = |name: &str, shape| {
        p.materials
            .entries
            .iter()
            .position(|e| e.state.id.name() == name && e.geometry == shape)
            .unwrap()
    };
    let east = index("oak_stairs", Shape::Stairs(1, false));
    let north = index("stone_stairs", Shape::Stairs(0, false));
    let south = index("spruce_stairs", Shape::Stairs(2, false));
    let inverted = index("spruce_stairs", Shape::Stairs(2, true));
    let at = Block([x + 2, y, z]);
    put(&mut p, at.0, Some(east));
    put(&mut p, [x + 1, y, z], Some(north));
    assert_eq!(resolved(&p, at), 3584);
    put(&mut p, [x + 3, y, z], Some(south));
    assert_eq!(resolved(&p, at), 2560);
    put(&mut p, [x + 3, y, z], Some(inverted));
    assert_eq!(resolved(&p, at), 3584);
    put(&mut p, [x + 1, y, z], None);
    assert_eq!(resolved(&p, at), 3072);
}
