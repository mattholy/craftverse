use super::model_tests::{brick_pack, platform};
use super::*;
use crate::{
    flow::tests::{put, reload},
    table_pack_tests::{click, panel},
};
use serde_json::{Value, json};

fn pack(addon: bool, name: &str, slots: usize) -> String {
    let states: Vec<_> = ["north", "east", "south", "west"]
        .into_iter()
        .flat_map(|f| ["single", "left", "right"].map(|t| json!({"facing":f,"type":t})))
        .collect();
    let mut pack = brick_pack(addon, "elements", &states);
    let package = &mut pack["packages"][0];
    if !addon {
        let mut game: Value = serde_json::from_str(package["game"].as_str().unwrap()).unwrap();
        game.as_object_mut().unwrap().remove("circuit");
        package["game"] = json!(game.to_string());
    }
    let files = &mut package["files"];
    let key = format!("data/blocks/{name}.json");
    let mut block: Value = serde_json::from_str(files[&key].as_str().unwrap()).unwrap();
    block["definition"]["elements"] = json!([[2, 0, 2, 14, 13, 14]]);
    files[key] = json!(block.to_string());
    let mut book: Value =
        serde_json::from_str(files["data/workshop.json"].as_str().unwrap()).unwrap();
    book["blockUses"] = json!([{"block":block["id"],"kind":"storage","slots":slots,"facePlayer":true,"paired":true}]);
    files["data/workshop.json"] = json!(book.to_string());
    pack.to_string()
}

fn edit(p: &mut Play, yaw: f32, pitch: f32, place: bool) {
    p.input.advance();
    let cmd = p.request_edit(yaw, pitch, place, "0").unwrap();
    assert_eq!(p.commit_edit(&cmd), "ok");
    assert_eq!(p.commit_edit(&cmd), "stale");
}

#[test]
fn paired_storage_addon_and_standalone_keep_cross_chunk_inventories() {
    const WORLD: &str = "local:save:paired";
    const USE: &str = r#"{"verb":"use","yaw":0,"pitch":-0.56,"slot":0}"#;
    for (addon, ns, name, n) in [(true, "bay", "brick", 4), (false, "shoal", "salt_brick", 3)] {
        assert!(Play::open(42, false, &pack(addon, name, 28)).is_none());
        let data = pack(addon, name, n);
        let open = || Play::open(42, false, &data).unwrap();
        let mut p = open();
        assert!(p.bind_world(WORLD));
        let [x, y, z] = platform(&mut p);
        let z = z.div_euclid(SIDE) * SIDE;
        let a = Block([x + 2, y, z]);
        let b = Block([x + 2, y, z - 1]);
        assert_ne!(a.split().0, b.split().0);
        let base = p.materials.initial[&p.game.layers.base];
        for dz in -2..=0 {
            for dx in [0, 2] {
                put(&mut p, [x + dx, y - 1, z + dz], Some(base));
            }
        }
        let id = format!("{ns}:item:{name}");
        p.items.backpack =
            serde_json::from_value(json!([{"item":id,"count":4},{"item":id,"count":2}])).unwrap();
        p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
        edit(&mut p, 0., -0.68, true);
        assert_eq!(p.command(p.epoch(), USE), "ok");
        click(&mut p, "backpack", 1, false);
        click(&mut p, "grid", n - 1, false);
        p.close_panel();
        if addon {
            // Secondary use against a side adopts the existing facing.
            p.actor.body = p.game.actor.body(Block([x + 2, y, z - 3])).unwrap();
            p.input.secondary = true;
            edit(&mut p, std::f32::consts::FRAC_PI_2, -0.45, true);
            p.input.secondary = false;
        } else {
            p.actor.body = p.game.actor.body(Block([x, y, z - 1])).unwrap();
            edit(&mut p, 0., -0.68, true);
        }
        assert_eq!(p.storage_pair(a), Some(Some([b, a])));
        p.actor.body = p.game.actor.body(Block([x, y, z - 2])).unwrap();
        edit(&mut p, 0., -0.68, true);
        assert_eq!(p.storage_pair(Block([x + 2, y, z - 2])), Some(None));
        p.actor.body = p.game.actor.body(Block([x, y, z - 1])).unwrap();
        let mut q = reload(&mut p, open());
        assert!(q.bind_world(WORLD));
        assert_eq!(q.command(q.epoch(), USE), "ok");
        let slots = panel(&mut q)["slots"].take();
        let chunk = ChunkPos::from(a);
        q.loaded.remove(&chunk);
        assert!(panel(&mut q).is_null());
        assert_eq!(q.command(q.epoch(), USE), "rejected");
        q.loaded.insert(chunk);
        assert_eq!(q.command(q.epoch(), USE), "ok");
        assert_eq!(panel(&mut q)["slots"], slots);
        assert_eq!(slots.as_array().unwrap().len(), 2 * n);
        assert_eq!(slots[2 * n - 1], json!({"item":id,"count":2}));
        q.close_panel();
        edit(&mut q, 0., -0.56, false);
        assert_eq!(q.storage_pair(a), Some(None));
        assert_eq!(
            q.port_at(a).unwrap().cargo[n - 1]
                .as_ref()
                .unwrap()
                .count
                .get(),
            2
        );
        assert_eq!(q.sim.drops[&q.instance].len(), 1);
        // Crouching against the floor between two singles keeps all three separate.
        q.input.secondary = true;
        edit(&mut q, 0., -0.68, true);
        assert_eq!(q.storage_pair(b), Some(None));
        assert_eq!(q.storage_pair(a), Some(None));
    }
}
