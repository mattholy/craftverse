//! Replay the survival loop through normal host inputs with two data-only packages.
use super::*;
use serde_json::{Value, json};

fn replay(
    selection: Value,
    seed: u64,
    source: &str,
    yields: &[(&str, u16)],
    recipe: &str,
    item: &str,
    placed: &str,
) {
    let bytes = selection.to_string();
    let open = || Play::open(seed, false, &bytes).unwrap();
    let reopen = |p: &mut Play| {
        let mut q = open();
        let keys = p.take_regions();
        assert!(keys.iter().any(|key| key == "simulation"));
        for key in keys {
            assert!(q.restore_region(&key, &p.region(&key).unwrap()));
        }
        assert!(q.restore_player(&p.player()));
        assert!(q.restore_items(&p.items()));
        assert!(q.bind_world("local:save:workshop"));
        q
    };
    let step = |p: &mut Play| {
        p.step(0., 0., 0., false, false, false);
    };
    let mut p = open();
    assert!(p.bind_world("local:save:workshop"));
    assert!(p.items.backpack.iter().all(Option::is_none));
    // Both seeds put a natural step beside the player, within pickup range.
    let pitch = -1.1;
    let at = p.pick(0., pitch).unwrap().block;
    assert_eq!(p.block_name(at.0).unwrap().as_str(), source);
    for result in ["working", "ok"] {
        step(&mut p);
        let request = p.request_edit(0., pitch, false, "0").unwrap();
        assert_eq!(p.commit_edit(&request), result);
        assert_eq!(p.commit_edit(&request), "stale");
    }
    assert!(p.block_name(at.0).is_none());
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), yields.len());
    for (drop, &(id, count)) in drops.iter().zip(yields) {
        assert_eq!(drop.at, at.0);
        assert_eq!(drop.stack.item.as_str(), id);
        assert_eq!(drop.stack.count.get(), count);
    }
    assert_eq!(p.command(p.epoch(), r#"{"pickup":0}"#), "rejected");
    for _ in 0..10 {
        step(&mut p);
    }
    let mut p = reopen(&mut p);
    assert!(p.block_name(at.0).is_none());
    for _ in 10..29 {
        step(&mut p);
    }
    assert!(p.items.backpack.iter().all(Option::is_none));
    step(&mut p);
    assert!(p.sim.drops.get(&p.instance).is_none_or(Vec::is_empty));
    for &(id, count) in yields {
        let stack = p
            .items
            .backpack
            .iter()
            .flatten()
            .find(|s| s.item.as_str() == id)
            .unwrap();
        assert_eq!(stack.count.get(), count);
    }
    let action = json!({"recipe":recipe}).to_string();
    assert_eq!(p.command(p.epoch(), &action), "ok");
    assert_eq!(p.command(p.epoch(), r#""craft""#), "ok");
    assert_eq!(p.command(p.epoch(), &action), "rejected");
    let slot = p
        .items
        .backpack
        .iter()
        .position(|s| s.as_ref().is_some_and(|s| s.item.as_str() == item))
        .unwrap();
    let request = p.request_edit(0., pitch, true, &slot.to_string()).unwrap();
    assert_eq!(p.commit_edit(&request), "ok");
    let mut q = reopen(&mut p);
    step(&mut q);
    assert_eq!(q.pick(0., pitch).unwrap().block, at);
    assert_eq!(q.block_name(at.0).unwrap().as_str(), placed);
    let voxel = q.world.get(at).unwrap().unwrap();
    assert_eq!(
        q.materials.entries[voxel.id.index() as usize]
            .state
            .properties["finish"],
        "polished"
    );
    assert_eq!(q.items.backpack, p.items.backpack);
    assert!(
        q.items
            .backpack
            .iter()
            .flatten()
            .all(|s| s.item.as_str() != item)
    );
    assert!(q.sim.drops.get(&q.instance).is_none_or(Vec::is_empty));
}

#[test]
fn official_addon_mines_raw_bricks_and_places_polished_bricks() {
    // In-memory copy of bay. Its existing recipe accepts two different dependency items.
    let mut book: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/packs/bay/data/workshop.json"
    ))
    .unwrap();
    book["gathering"] = json!({
        "tables":[{"id":"bay:loot_table:brick", "drops":[
            {"stack":{"item":"craftverse:item:stone","count":1}},
            {"stack":{"item":"craftverse:item:dirt","count":1}}
        ]}],
        "harvest":[{"block":"bay:block:brick","ticks":2,"table":"bay:loot_table:brick","worldDrop":true}]
    });
    let terrain = json!({"version":1,"requires":["craftverse"],"biomes":[{
        "id":"bay:biome:strand","targets":["craftverse:dimension:surface"],
        "habitat":"Any","weight":1,"priority":10,"paint":{"top":"bay:block:brick"}
    }]});
    let addon = json!({
        "manifest":include_str!("../../../../tests/fixtures/packs/bay/manifest.json"),
        "digest":"bay-harvest",
        "files":{
            "data/blocks/brick.json":include_str!("../../../../tests/fixtures/packs/bay/data/blocks/brick.json"),
            "data/workshop.json":book.to_string(),
            "data/worldgen.json":terrain.to_string()
        }
    });
    let mut missing = ecology::tests::selection();
    missing["roots"]["bay"] = json!("*");
    missing["packages"]
        .as_array_mut()
        .unwrap()
        .push(addon.clone());
    assert!(Play::open(4, false, &missing.to_string()).is_none());

    let pack = craftverse_content::official_package("official");
    let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
    let selection = json!({
        "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[addon,{
            "manifest":pack.manifest,"digest":pack.digest,"files":files,
            "game":include_str!("../../../content/game.json")
        }]
    });
    replay(
        selection,
        4,
        "bay:block:brick",
        &[("craftverse:item:stone", 1), ("craftverse:item:dirt", 1)],
        "bay:recipe:polish",
        "bay:item:brick",
        "bay:block:brick",
    );
}

#[test]
fn standalone_root_collects_salt_and_places_a_brick() {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let root = &mut selection["packages"][0];
    root["digest"] = json!("shoal-harvest");
    // Drops also need to persist and advance in a world without weather.
    let mut game: Value = serde_json::from_str(root["game"].as_str().unwrap()).unwrap();
    for key in [
        "climate", "fluid", "fire", "crop", "fauna", "combat", "circuit",
    ] {
        game.as_object_mut().unwrap().remove(key);
    }
    root["game"] = json!(game.to_string());
    let file = &mut root["files"]["data/workshop.json"];
    let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
    book["starts"][0]["survivalItems"] = json!([]);
    book["gathering"]["harvest"][0] = json!({
        "block":"shoal:block:crust","ticks":2,"table":"shoal:loot_table:crust","worldDrop":true
    });
    *file = json!(book.to_string());
    book["gathering"]["harvest"][0]["worldDrop"] = json!("true");
    let mut bad = selection.clone();
    bad["packages"][0]["files"]["data/workshop.json"] = json!(book.to_string());
    assert!(Play::open(42, false, &bad.to_string()).is_none());
    replay(
        selection,
        42,
        "shoal:block:crust",
        &[("shoal:item:salt", 3)],
        "shoal:recipe:pack",
        "shoal:item:salt_brick",
        "shoal:block:salt_brick",
    );
}
