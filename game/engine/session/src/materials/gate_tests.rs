use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload, tick};
use serde_json::json;
use std::f32::consts::PI;

const WORLD: &str = "local:save:gates";

fn place(p: &mut Play, item: &str) -> Block {
    let [x, y, z] = platform(p);
    p.items.backpack = serde_json::from_value(json!([{"item":item,"count":1}])).unwrap();
    let event = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    assert_eq!(p.commit_edit(&event), "stale");
    assert!(p.items.backpack[0].is_none());
    Block([x + 2, y, z])
}

fn use_at(p: &mut Play, yaw: f32, pitch: f32) -> String {
    let cmd = json!({"verb":"use","yaw":yaw,"pitch":pitch,"slot":0});
    p.command(p.epoch(), &cmd.to_string())
}

fn check(p: &Play, at: Block, direction: u8, open: bool, powered: bool) {
    let v = p.world.get(at).unwrap().unwrap();
    let e = &p.materials.entries[v.id.index() as usize];
    assert_eq!(e.state.properties["powered"], powered.to_string());
    assert_eq!(e.state.properties["open"], open.to_string());
    assert_eq!(
        e.geometry,
        if open {
            Shape::OpenGate(direction)
        } else {
            Shape::Gate(direction)
        }
    );
    let space = Space {
        world: &p.world,
        shapes: &p.shapes,
    };
    for y in [0, UNIT + 400] {
        let body = Aabb::new(at, [480, y, 480], [64; 3]).unwrap();
        assert_eq!(space.overlaps(body).unwrap().contains(&at), !open);
    }
}

#[test]
fn gate_opens_away_from_player_and_stays_connected_in_walls() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let at @ Block([x, y, z]) = place(&mut p, "craftverse:item:oak_fence_gate");
    let side = Block([x, y, z + 1]);
    let parts = |p: &Play, b| {
        p.shapes
            .resolve(b, p.world.get(b).unwrap().unwrap(), false, |a| {
                p.world.get(a).ok().flatten()
            })
    };
    assert_eq!(parts(&p, at).boxes()[0][4], 16);
    let wall = p.materials.initial["craftverse:block:cobblestone_wall"];
    put(&mut p, side.0, Some(wall));
    assert_eq!(parts(&p, at).boxes()[0][4], 13);
    check(&p, at, 1, false, false);
    p.set_permissions(Permissions {
        use_items: false,
        ..Permissions::LOCAL
    });
    assert_eq!(use_at(&mut p, 0., -0.51), "rejected");
    p.set_permissions(Permissions::LOCAL);
    p.actor.body = p.game.actor.body(Block([x + 2, y, z])).unwrap();
    assert_eq!(use_at(&mut p, PI, -0.51), "ok");
    check(&p, at, 3, true, false);
    assert_eq!(parts(&p, at).boxes()[0][4], 13);
    assert_eq!(parts(&p, side).boxes().len(), 2);
    let fence = p.materials.initial["craftverse:block:nether_brick_fence"];
    put(&mut p, side.0, Some(fence));
    assert_eq!(parts(&p, at).boxes()[0][4], 16);
    assert_eq!(parts(&p, side).boxes().len(), 3);
    assert!(p.pick(PI, -0.51).is_none_or(|h| h.block != at));
    for _ in 0..36 {
        p.step(PI, 0., 100., false, false, false);
    }
    assert!(p.actor.body.origin().0.0[0] < x);
}

#[test]
fn powered_gate_remembers_manual_override_and_defers_obstructed_close() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let at @ Block([x, y, z]) = place(&mut p, "craftverse:item:oak_fence_gate");
    let lever = Block([x, y, z - 1]);
    let i = p.materials.initial["craftverse:block:lever"];
    let floor = p.materials.initial[&p.game.layers.base];
    put(&mut p, [x, y - 1, z - 1], Some(floor));
    put(&mut p, lever.0, Some(i));
    p.track_port(lever, Some(p.voxel(i)));
    let flip = |p: &mut Play| {
        let yaw = (-1_f32).atan2(2.);
        assert_eq!(p.pick(yaw, -0.48).unwrap().block, lever);
        assert_eq!(use_at(p, yaw, -0.48), "ok");
        tick(p, 1);
    };
    flip(&mut p);
    check(&p, at, 1, true, true);
    assert_eq!(use_at(&mut p, 0.2, -0.51), "ok");
    tick(&mut p, 3);
    check(&p, at, 1, false, true);
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(WORLD));
    tick(&mut q, 2);
    check(&q, at, 1, false, true);
    flip(&mut q);
    check(&q, at, 1, false, false);
    flip(&mut q);
    check(&q, at, 1, true, true);
    let body = q.actor.body;
    q.actor.body = q.game.actor.body(at).unwrap();
    put(&mut q, lever.0, None);
    q.track_port(lever, None);
    tick(&mut q, 1);
    check(&q, at, 1, true, true);
    q.actor.body = body;
    tick(&mut q, 1);
    check(&q, at, 1, false, false);
}

#[test]
fn addon_and_independent_gates_toggle_reopen_and_drop_once() {
    let states: Vec<_> = ["north", "east", "south", "west"]
        .into_iter()
        .flat_map(|f| {
            ["false", "true"].into_iter().flat_map(move |o| {
                ["false", "true"].map(move |w| json!({"facing":f,"open":o,"powered":w}))
            })
        })
        .collect();
    for (addon, id) in [(true, "bay:item:brick"), (false, "shoal:item:salt_brick")] {
        let bad = brick_pack(addon, "gate", &states[..15]);
        assert!(Play::open(42, false, &bad.to_string()).is_none());
        let mut pack = brick_pack(addon, "gate", &states);
        if !addon {
            let source = &mut pack["packages"][0]["game"];
            let mut game: serde_json::Value =
                serde_json::from_str(source.as_str().unwrap()).unwrap();
            game.as_object_mut().unwrap().remove("circuit");
            *source = json!(game.to_string());
        }
        let data = pack.to_string();
        let open = || Play::open(42, false, &data).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let at = place(&mut p, id);
        assert_eq!(p.port_at(at).is_some(), addon);
        assert_eq!(use_at(&mut p, 0., -0.51), "ok");
        check(&p, at, 1, true, false);
        let mut q = reload(&mut p, open());
        assert!(q.bind_world(WORLD));
        check(&q, at, 1, true, false);
        assert_eq!(use_at(&mut q, 0.2, -0.51), "ok");
        check(&q, at, 1, false, false);
        assert_eq!(use_at(&mut q, 0., -0.51), "ok");
        let dig = q.request_edit(0.2, -0.51, false, "0").unwrap();
        assert_eq!(q.commit_edit(&dig), "ok");
        assert_eq!(q.commit_edit(&dig), "stale");
        assert!(q.port_at(at).is_none());
        let drops = &q.sim.drops[&q.instance];
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].stack.item.as_str(), id);
    }
}
