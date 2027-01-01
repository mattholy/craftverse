use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload, tick};
use serde_json::{Value, json};
use std::f32::consts::{FRAC_PI_2, PI};

const WORLD: &str = "local:save:mounts";

fn edit(p: &mut Play, yaw: f32, pitch: f32, place: bool) -> String {
    p.input.advance();
    let event = p.request_edit(yaw, pitch, place, "0").unwrap();
    let result = p.commit_edit(&event);
    assert_eq!(p.commit_edit(&event), "stale");
    result
}

fn hold(p: &mut Play, id: &str) {
    p.items.backpack = serde_json::from_value(json!([{"item":id,"count":1}])).unwrap();
}

#[test]
fn standing_light_and_water_recovery() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let at = Block([x + 2, y, z]);
    let liquid = p.materials.liquid;
    let (_, layers) = p
        .bind_tile_models(
            &["torch", "wall_torch"]
                .map(|name| TileBinding::Block(format!("craftverse:block:{name}"))),
        )
        .unwrap();
    assert_eq!(layers[1][0], 0);
    assert_eq!(layers[2][0], 3 | 8192 | (3 << 14));
    for (name, brightness) in [("torch", 14), ("soul_torch", 10), ("copper_torch", 14)] {
        let id = format!("craftverse:item:{name}");
        hold(&mut p, &id);
        assert_eq!(edit(&mut p, 0., -0.68, true), "ok");
        let v = p.world.get(at).unwrap().unwrap();
        assert_eq!(p.shapes.shape(v), Shape::Empty);
        assert_eq!(p.light.get(at).unwrap().local, brightness);
        assert_eq!(
            p.light.get(Block([x + 1, y, z])).unwrap().local,
            brightness - 1
        );
        assert_eq!(p.pick(0., -0.56).unwrap().block, at);
        if name == "copper_torch" {
            put(&mut p, [x + 2, y + 1, z], Some(liquid));
            tick(&mut p, 12);
            assert_eq!(p.world.get(at).unwrap(), Some(p.voxel(liquid)));
        } else {
            hold(&mut p, "craftverse:item:wooden_pickaxe");
            p.items.backpack[0].as_mut().unwrap().durability = Some(1);
            assert_eq!(edit(&mut p, 0., -0.56, false), "ok");
            assert_eq!(p.items.backpack[0].as_ref().unwrap().durability, Some(1));
        }
        assert_eq!(p.light.get(at).map_or(0, |l| l.local), 0);
        let drops = p.sim.drops.get_mut(&p.instance).unwrap();
        assert_eq!(drops.len(), 1);
        assert_eq!(drops.pop().unwrap().stack.item.as_str(), id);
    }
}

#[test]
fn support_loss_reserves_all_four_drops_before_removal() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world(WORLD));
    let [x, y, z] = platform(&mut p);
    let support = Block([x + 3, y, z]);
    let solid = p.materials.initial["craftverse:block:oak_planks"];
    hold(&mut p, "craftverse:item:soul_torch");
    let slab = p.materials.initial["craftverse:block:oak_slab"];
    put(&mut p, support.0, Some(slab));
    assert_eq!(p.pick(0., -0.45).unwrap().block, support);
    assert_eq!(edit(&mut p, 0., -0.45, true), "rejected");
    let ceiling = [x + 3, y + 3, z];
    put(&mut p, ceiling, Some(solid));
    assert_eq!(p.pick(0., 0.45).unwrap().normal, [0, -1, 0]);
    assert_eq!(edit(&mut p, 0., 0.45, true), "rejected");
    assert!(p.items.backpack[0].is_some());
    put(&mut p, support.0, Some(solid));
    for (dx, dz, yaw, face) in [
        (0, -1, FRAC_PI_2, Facing::North),
        (0, 1, -FRAC_PI_2, Facing::South),
        (1, 0, PI, Facing::East),
        (-1, 0, 0., Facing::West),
    ] {
        p.actor.body = p
            .game
            .actor
            .body(Block([x + 3 + 3 * dx, y, z + 3 * dz]))
            .unwrap();
        hold(&mut p, "craftverse:item:soul_torch");
        assert_eq!(edit(&mut p, yaw, -0.45, true), "ok");
        let at = Block([x + 3 + dx, y, z + dz]);
        assert_eq!(p.pick(yaw, -0.45).unwrap().block, at);
        assert_eq!(
            p.world.get(at).unwrap().unwrap().state.unwrap().facing,
            face
        );
    }
    let mounts = p.attached_to(support).unwrap();
    assert_eq!(mounts.len(), 4);
    assert_eq!(p.pick(0., -0.28).unwrap().block, support);
    assert_eq!(
        p.harvest_into_world(0., -0.28, support, vec![mounts[0].1.clone(); 253]),
        "full"
    );
    assert_eq!(p.attached_to(support).unwrap(), mounts);
    let mut burned = reload(&mut p, Play::new(42, false));
    burned.remove_with_attachments(&[support]).unwrap();
    assert_eq!(p.harvest_into_world(0., -0.28, support, vec![]), "ok");
    for q in [&p, &burned] {
        assert!(q.world.get(support).unwrap().is_none());
        for (at, _) in &mounts {
            assert!(q.world.get(*at).unwrap().is_none());
        }
        let drops = &q.sim.drops[&q.instance];
        assert_eq!(drops.len(), 4);
        assert!(drops.iter().all(|d| d.stack.item.name() == "soul_torch"));
    }
}

#[test]
fn addon_and_standalone_wall_variant_cross_chunk_reload() {
    for (addon, ns, name) in [(true, "bay", "brick"), (false, "shoal", "salt_brick")] {
        let mut pack = brick_pack(addon, "elements", &[json!({})]);
        let package = &mut pack["packages"][0];
        if !addon {
            let mut game: Value = serde_json::from_str(package["game"].as_str().unwrap()).unwrap();
            for k in ["circuit", "returnGate", "fire"] {
                game.as_object_mut().unwrap().remove(k);
            }
            package["game"] = json!(game.to_string());
        }
        let wall = format!("{ns}:block:sconce");
        let files = &mut package["files"];
        let key = format!("data/blocks/{name}.json");
        let mut block: Value = serde_json::from_str(files[&key].as_str().unwrap()).unwrap();
        let def = &mut block["definition"];
        def["collision"] = json!("empty");
        def["elements"] = json!([[7, 0, 7, 9, 10, 9]]);
        def["wallVariant"] = json!(wall);
        files[key] = json!(block.to_string());
        assert!(Play::open(42, false, &pack.to_string()).is_none());
        let files = &mut pack["packages"][0]["files"];
        block["id"] = json!(wall);
        let def = &mut block["definition"];
        def.as_object_mut().unwrap().remove("wallVariant");
        def["initial"] = json!({"facing":"north"});
        def["states"] = json!(
            ["north", "east", "south", "west"]
                .map(|f| json!({"properties":{"facing":f},"brightness":11}))
        );
        def["elements"] = json!([[7, 3, 11, 9, 13, 16]]);
        files["data/blocks/sconce.json"] = json!(block.to_string());
        let mut book: Value =
            serde_json::from_str(files["data/workshop.json"].as_str().unwrap()).unwrap();
        let rules = book["gathering"]["harvest"].as_array_mut().unwrap();
        rules.push(json!({
            "block":wall, "worldDrop":true, "ticks":1, "wear":0,
            "table":format!("{ns}:loot_table:single")
        }));
        files["data/workshop.json"] = json!(book.to_string());
        let data = pack.to_string();
        let open = || Play::open(42, false, &data).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let seam = (x.div_euclid(SIDE) + 1) * SIDE;
        let at = Block([seam - 1, y, z]);
        p.actor.body = p.game.actor.body(Block([seam - 3, y, z])).unwrap();
        let solid = p.materials.initial[&p.game.layers.base];
        put(&mut p, [seam, y, z], Some(solid));
        let id = format!("{ns}:item:{name}");
        hold(&mut p, &id);
        assert_eq!(edit(&mut p, 0., -0.45, true), "ok");
        assert!(p.items.backpack[0].is_none());
        let mut q = reload(&mut p, open());
        assert!(q.bind_world(WORLD));
        assert_eq!(q.pick(0., -0.45).unwrap().block, at);
        assert_eq!(q.light.get(at).unwrap().local, 11);
        assert_eq!(edit(&mut q, 0., -0.45, false), "ok");
        assert!(q.world.get(at).unwrap().is_none());
        assert_eq!(q.sim.drops[&q.instance][0].stack.item.as_str(), id);
    }
}
