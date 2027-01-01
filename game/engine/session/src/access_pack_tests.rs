//! Exercise package-defined panels in survival without registering a circuit.
use super::*;
use serde_json::{Value, json};

fn without_circuit(source: &str) -> String {
    let mut game: Value = serde_json::from_str(source).unwrap();
    game.as_object_mut().unwrap().remove("circuit");
    game.to_string()
}

fn replay(
    selection: Value,
    seed: u64,
    source: &str,
    recipe: &str,
    item: &str,
    binding: &Value,
    slots: usize,
) {
    const SAVE: &str = "local:save:panels";
    const USE: &str = r#"{"verb":"use","yaw":0,"pitch":-1.1,"slot":0}"#;
    const PANEL: &str = r#""block_panel""#;
    let selection = selection.to_string();
    let open = || Play::open(seed, false, &selection).unwrap();
    let mut p = open();
    assert!(p.bind_world(SAVE));
    assert_eq!(p.command(p.epoch(), r#""ports""#), "no");
    let at = p.pick(0., -1.1).unwrap().block;
    assert_eq!(p.block_name(at.0).unwrap().as_str(), source);
    for _ in 0..12 {
        p.step(0., 0., 0., false, false, false);
        let dig = p.request_edit(0., -1.1, false, "0").unwrap();
        match p.commit_edit(&dig).as_str() {
            "working" => continue,
            "ok" => break,
            result => panic!("unexpected dig result {result}"),
        }
    }
    assert!(p.block_name(at.0).is_none());
    let select = json!({"recipe":recipe}).to_string();
    assert_eq!(p.command(p.epoch(), &select), "ok");
    assert_eq!(p.command(p.epoch(), r#""craft""#), "ok");
    let slot = p
        .items
        .backpack
        .iter()
        .position(|s| s.as_ref().is_some_and(|s| s.item.as_str() == item))
        .unwrap();
    p.step(0., 0., 0., false, false, false);
    let place = p.request_edit(0., -1.1, true, &slot.to_string()).unwrap();
    assert_eq!(p.commit_edit(&place), "ok");

    let use_block = |p: &mut Play| {
        assert_eq!(p.pick(0., -1.1).unwrap().block, at);
        assert_eq!(p.block_name(at.0).unwrap().as_str(), binding["block"]);
        assert_eq!(p.command(p.epoch(), PANEL), "null");
        assert_eq!(p.command(p.epoch(), USE), "ok");
        let view: Value = serde_json::from_str(&p.command(p.epoch(), PANEL)).unwrap();
        assert_eq!(view["block"], binding["block"]);
        assert_eq!(view["kind"], binding["kind"]);
        assert_eq!(view["slots"], json!(vec![Value::Null; slots]));
        view
    };
    let view = use_block(&mut p);
    // Saving with a panel open restores the block, never the authority to read it.
    let mut q = open();
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert!(q.restore_player(&p.player()));
    assert!(q.restore_items(&p.items()));
    assert!(q.bind_world(SAVE));
    let restored = use_block(&mut q);
    assert_eq!(restored, view);
    q.set_permissions(Permissions {
        use_items: false,
        ..Permissions::LOCAL
    });
    assert_eq!(q.command(q.epoch(), PANEL), "null");
    assert_eq!(q.command(q.epoch(), USE), "rejected");
    assert_eq!(q.command(q.epoch(), PANEL), "null");
    q.set_permissions(Permissions::LOCAL);
    let reopened = use_block(&mut q);
    let mut expected = restored;
    if binding["kind"] == "crafting" {
        // The same stacks do not make a prior session's click valid again.
        let revision = reopened["revision"].as_u64().unwrap();
        assert!(revision > expected["revision"].as_u64().unwrap());
        expected["revision"] = json!(revision);
    }
    assert_eq!(reopened, expected);
}

#[test]
fn addon_brick_opens_its_own_storage() {
    let binding = json!({"block":"bay:block:brick","kind":"storage","slots":13});
    let mut book: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/packs/bay/data/workshop.json"
    ))
    .unwrap();
    book["blockUses"] = json!([binding]);
    book["gathering"] = json!({
        "tables":[{"id":"bay:loot_table:brick","drops":[
            {"stack":{"item":"craftverse:item:stone","count":1}},
            {"stack":{"item":"craftverse:item:dirt","count":1}}
        ]}],
        "harvest":[{"block":"bay:block:brick","ticks":2,"table":"bay:loot_table:brick"}]
    });
    let terrain = json!({"version":1,"requires":["craftverse"],"biomes":[{
        "id":"bay:biome:strand","targets":["craftverse:dimension:surface"],
        "habitat":"Any","weight":1,"priority":10,"paint":{"top":"bay:block:brick"}
    }]});
    let addon = json!({
        "manifest":include_str!("../../../../tests/fixtures/packs/bay/manifest.json"),
        "digest":"bay-panels",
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

    let pack = craftverse_content::official_package("official-panels");
    let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
    let selection = json!({
        "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[addon,{
            "manifest":pack.manifest,"digest":pack.digest,"files":files,
            "game":without_circuit(include_str!("../../../content/game.json"))
        }]
    });
    replay(
        selection,
        4,
        "bay:block:brick",
        "bay:recipe:polish",
        "bay:item:brick",
        &binding,
        13,
    );
}

#[test]
fn standalone_salt_brick_uses_the_declared_panel() {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let root = &mut selection["packages"][0];
    root["game"] = json!(without_circuit(root["game"].as_str().unwrap()));
    let file = "data/workshop.json";
    let mut book: Value = serde_json::from_str(root["files"][file].as_str().unwrap()).unwrap();
    for (binding, slots) in [
        (
            json!({"block":"shoal:block:salt_brick","kind":"crafting"}),
            9,
        ),
        (
            json!({"block":"shoal:block:salt_brick","kind":"processing","station":"shoal:station:press"}),
            1,
        ),
    ] {
        book["blockUses"] = json!([binding]);
        let mut packages = selection.clone();
        packages["packages"][0]["digest"] = json!(format!("shoal-panels-{slots}"));
        packages["packages"][0]["files"][file] = json!(book.to_string());
        replay(
            packages,
            42,
            "shoal:block:crust",
            "shoal:recipe:pack",
            "shoal:item:salt_brick",
            &binding,
            slots,
        );
    }
}
