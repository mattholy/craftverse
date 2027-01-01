use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload};
use craftverse_engine::coords::SIDE;
use serde_json::{Value, json};
use std::f32::consts::FRAC_PI_2;

const WORLD: &str = "local:save:fences";

fn edit(p: &mut Play, yaw: f32, place: bool) -> String {
    p.input.advance();
    let event = p
        .request_edit(yaw, if place { -0.68 } else { -0.51 }, place, "0")
        .unwrap();
    let result = p.commit_edit(&event);
    assert_eq!(p.commit_edit(&event), "stale");
    result
}

fn assert_links(p: &Play, at: Block, mask: u8) {
    let v = p.world.get(at).unwrap().unwrap();
    for solid in [true, false] {
        let parts = p
            .shapes
            .resolve(at, v, solid, |b| p.world.get(b).ok().flatten());
        let boxes = parts.boxes();
        assert_eq!(
            boxes.len(),
            1 + mask.count_ones() as usize * if solid { 1 } else { 2 }
        );
        assert_eq!(boxes[0], [6, 0, 6, 10, if solid { 24 } else { 16 }, 10]);
        for (d, (axis, edge)) in [(2, 0), (3, 16), (5, 16), (0, 0)].into_iter().enumerate() {
            let heights = boxes[1..]
                .iter()
                .filter(|b| b[axis] == edge)
                .map(|b| (b[1], b[4]))
                .collect::<Vec<_>>();
            if mask & (1 << d) == 0 {
                assert!(heights.is_empty());
            } else if solid {
                assert_eq!(heights, [(0, 24)]);
            } else {
                assert_eq!(heights, [(6, 9), (12, 15)]);
            }
        }
    }
}

#[test]
fn all_fences_connect_in_four_directions_and_drop_once() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let at = Block([x + 2, y, z]);
    let ids = p
        .materials
        .build
        .iter()
        .filter(|(id, _)| id.name().ends_with("_fence"))
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 14);
    for id in ids {
        p.items.backpack = serde_json::from_value(json!([{"item":id,"count":1}])).unwrap();
        assert_eq!(edit(&mut p, 0., true), "ok");
        assert!(p.items.backpack[0].is_none());
        let post = p.world.get(at).unwrap().unwrap();
        assert_eq!(p.shapes.shape(post), Shape::Fence);
        let brick = id.name() == "nether_brick_fence";
        let neighbor = |name: &str| {
            p.materials
                .entries
                .iter()
                .find(|e| e.state.id.name() == name)
                .unwrap()
                .voxel
        };
        let wood = neighbor(if id.name() == "oak_fence" {
            "warped_fence"
        } else {
            "oak_fence"
        });
        let nether = neighbor("nether_brick_fence");
        for mask in 0..16 {
            for (d, (dx, dz)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
                let v = if (mask & (1 << d) != 0) == brick {
                    nether
                } else {
                    wood
                };
                p.world
                    .set(Block([x + 2 + dx, y, z + dz]), Some(v))
                    .unwrap();
            }
            assert_links(&p, at, mask);
        }
        for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            p.world.set(Block([x + 2 + dx, y, z + dz]), None).unwrap();
        }
        assert_links(&p, at, 0);
        let tool = if brick {
            "wooden_pickaxe"
        } else {
            "wooden_axe"
        };
        p.items.backpack[0] = serde_json::from_value(
            json!({"item":format!("craftverse:item:{tool}"),"count":1,"durability":1}),
        )
        .unwrap();
        for _ in 1..90 {
            assert_eq!(edit(&mut p, 0., false), "working");
        }
        assert!(p.sim.drops.is_empty());
        assert_eq!(edit(&mut p, 0., false), "ok");
        assert!(p.items.backpack[0].is_none());
        assert!(p.world.get(at).unwrap().is_none());
        let drops = p.sim.drops.remove(&p.instance).unwrap();
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].stack.item, id);
        assert_eq!(drops[0].stack.count.get(), 1);
        assert_eq!(drops[0].at, at.0);
    }
}

#[test]
fn fence_support_depends_on_the_touching_face_and_blocks_jumping() {
    let mut p = Play::new(42, false);
    let [x, y, z] = platform(&mut p);
    let at = Block([x + 2, y, z]);
    for name in ["oak_fence", "nether_brick_fence"] {
        let fence = p
            .materials
            .entries
            .iter()
            .find(|e| e.state.id.name() == name)
            .unwrap()
            .voxel;
        p.world.set(at, Some(fence)).unwrap();
        for (block, shape, joins) in [
            ("stone", Shape::Full, true),
            ("oak_leaves", Shape::Full, false),
            ("pumpkin", Shape::Full, false),
            ("shulker_box", Shape::Full, false),
            ("stone_slab", Shape::Full, true),
            ("stone_slab", Shape::LowerSlab, false),
            ("stone_slab", Shape::UpperSlab, false),
            ("oak_stairs", Shape::Stairs(3, false), true),
            ("oak_stairs", Shape::Stairs(1, true), false),
            ("oak_fence_gate", Shape::Gate(0), true),
            ("oak_fence_gate", Shape::Gate(1), false),
            ("glass_pane", Shape::Pane, false),
            ("cobblestone_wall", Shape::Wall, false),
        ] {
            let v = p
                .materials
                .entries
                .iter()
                .find(|e| e.state.id.name() == block && e.geometry == shape)
                .unwrap_or_else(|| panic!("{block} {shape:?}"))
                .voxel;
            p.world.set(Block([x + 3, y, z]), Some(v)).unwrap();
            assert_links(&p, at, if joins { 2 } else { 0 });
        }
    }
    p.world.set(Block([x + 3, y, z]), None).unwrap();
    let mut jumped = false;
    for i in 0..45 {
        p.step(0., 0., 100., i == 0, false, false);
        let Block([cx, cy, _]) = p.actor.body.origin().0;
        jumped |= cy > y;
        assert!(cx < x + 2);
    }
    assert!(jumped);
    p.world.set(at, None).unwrap();
    for _ in 0..24 {
        p.step(0., 0., 100., false, false, false);
    }
    assert!(p.actor.body.origin().0.0[0] >= x + 2);
}

fn fence_pack(addon: bool, fields: Value) -> Value {
    let mut pack = brick_pack(addon, "fence", &[json!({})]);
    let key = if addon {
        "data/blocks/brick.json"
    } else {
        "data/blocks/salt_brick.json"
    };
    let file = &mut pack["packages"][0]["files"][key];
    let mut block: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
    block["definition"]
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    *file = json!(block.to_string());
    pack
}

#[test]
fn fence_groups_reject_wrong_types_models_and_unknown_dependencies() {
    for fields in [
        json!({"fenceGroup":null}),
        json!({"fenceGroup":"shoal:block:reed"}),
        json!({"fenceGroup":"craftverse:fence_group:wood"}),
        json!({"fenceGroup":"shoal:fence_group:reed","model":"cube"}),
        json!({"noFenceSupport":true}),
    ] {
        assert!(Play::open(42, false, &fence_pack(false, fields).to_string()).is_none());
    }
    let invalid = fence_pack(true, json!({"fenceGroup":"craftverse:fence_group:missing"}));
    assert!(Play::open(42, false, &invalid.to_string()).is_none());
    let mut missing = fence_pack(true, json!({"fenceGroup":"craftverse:fence_group:wood"}));
    missing["packages"].as_array_mut().unwrap().truncate(1);
    assert!(Play::open(42, false, &missing.to_string()).is_none());
}

#[test]
fn addon_and_standalone_fences_join_across_a_seam_reload_and_disconnect() {
    for (addon, id, group) in [
        (true, "bay:item:brick", "craftverse:fence_group:wood"),
        (false, "shoal:item:salt_brick", "shoal:fence_group:reed"),
    ] {
        let selection = fence_pack(addon, json!({"fenceGroup":group})).to_string();
        let open = || Play::open(42, false, &selection).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let seam = (x.div_euclid(SIDE) + 1) * SIDE;
        let a = Block([seam - 1, y, z]);
        let b = Block([seam, y, z]);
        let floor = p.materials.initial[&p.game.layers.base];
        let first = if addon {
            "craftverse:item:oak_fence"
        } else {
            id
        };
        for (pos, item) in [(seam - 1, first), (seam, id)] {
            put(&mut p, [pos, y - 1, z], Some(floor));
            p.actor.body = p.game.actor.body(Block([pos, y, z - 2])).unwrap();
            p.items.backpack = serde_json::from_value(json!([{"item":item,"count":1}])).unwrap();
            assert_eq!(edit(&mut p, FRAC_PI_2, true), "ok");
            assert_links(&p, a, if pos == seam { 2 } else { 0 });
        }
        assert_links(&p, b, 8);
        let mut q = reload(&mut p, open());
        assert!(q.bind_world(WORLD));
        assert_links(&q, a, 2);
        assert_links(&q, b, 8);
        assert_eq!(edit(&mut q, FRAC_PI_2, false), "ok");
        assert!(q.world.get(b).unwrap().is_none());
        assert_links(&q, a, 0);
        let drops = &q.sim.drops[&q.instance];
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].stack.item.as_str(), id);
    }
}
