//! Package-defined panels in survival, with and without circuit devices.
use super::*;
use serde_json::{Value, json};
use table_pack_tests::{click, panel};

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
) -> Play {
    const SAVE: &str = "local:save:panels";
    const USE: &str = r#"{"verb":"use","yaw":0,"pitch":-1.1,"slot":0}"#;
    const PANEL: &str = r#""block_panel""#;
    let selection = selection.to_string();
    let open = || Play::open(seed, false, &selection).unwrap();
    let mut p = open();
    assert!(p.bind_world(SAVE));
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
        view
    };
    let mut view = use_block(&mut p);
    assert_eq!(view["slots"], json!(vec![Value::Null; slots]));
    let storage = binding["kind"] == "storage";
    if storage {
        // Use a real harvest leftover or the surviving chisel. The last cell
        // is package-defined and need not coincide with a workbench corner.
        let i = p.items.backpack.iter().position(Option::is_some).unwrap();
        let stack = view["backpack"][i].clone();
        click(&mut p, "backpack", i, false);
        click(&mut p, "grid", slots - 1, false);
        view = panel(&mut p);
        assert_eq!(view["slots"][slots - 1], stack);
        assert!(view["cursor"].is_null() && view["backpack"][i].is_null());
    }
    // Saving with a panel open restores the block, never the authority to read it.
    let mut q = open();
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert!(q.restore_player(&p.player()));
    assert!(q.restore_items(&p.items()));
    assert!(q.bind_world(SAVE));
    let restored = use_block(&mut q);
    // Click serials belong to a live session and are not saved with the inventory.
    view["revision"] = restored["revision"].clone();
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
    let mut expected = restored.clone();
    if binding["kind"] == "crafting" || storage {
        // The same stacks do not make a prior session's click valid again.
        let revision = reopened["revision"].as_u64().unwrap();
        assert!(revision > expected["revision"].as_u64().unwrap());
        expected["revision"] = json!(revision);
    }
    assert_eq!(reopened, expected);
    if storage {
        let stack = reopened["slots"][slots - 1].clone();
        let mut take = json!({"table":{"revision":restored["revision"],"action":{"quick":["grid",slots - 1]}}});
        assert_eq!(q.command(q.epoch(), &take.to_string()), "rejected");
        assert_eq!(panel(&mut q), reopened);
        take["table"]["revision"] = reopened["revision"].clone();
        assert_eq!(q.command(q.epoch(), &take.to_string()), "ok");
        let taken = panel(&mut q);
        assert_eq!(taken["slots"], json!(vec![Value::Null; slots]));
        assert_eq!(taken["backpack"][q.rules.capacity.min(9) - 1], stack);
    }
    q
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
            {"stack":{"item":"craftverse:item:dirt","count":1}},
            {"stack":{"item":"craftverse:item:chest","count":1}}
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
    let mut selection = json!({
        "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[addon,{
            "manifest":pack.manifest,"digest":pack.digest,"files":files,
            "game":without_circuit(include_str!("../../../content/game.json"))
        }]
    });
    let play = |selection| {
        replay(
            selection,
            4,
            "bay:block:brick",
            "bay:recipe:polish",
            "bay:item:brick",
            &binding,
            13,
        )
    };
    let mut plain = play(selection.clone());
    assert_eq!(plain.command(plain.epoch(), r#""ports""#), "no");
    selection["packages"][1]["game"] = json!(include_str!("../../../content/game.json"));
    let mut p = play(selection);
    assert_eq!(p.command(p.epoch(), r#""ports""#), "yes");
    // Place the recovered chest on a neighboring brick, bypassing its own use.
    let index = p
        .items
        .backpack
        .iter()
        .position(|s| {
            s.as_ref()
                .is_some_and(|s| s.item.as_str() == "craftverse:item:chest")
        })
        .unwrap();
    assert_eq!(p.command(p.epoch(), r#""cancel""#), "ok");
    p.step(0., 0., 0., false, true, false);
    let place = p.request_edit(0., -0.48, true, &index.to_string()).unwrap();
    assert_eq!(p.commit_edit(&place), "ok");
    p.step(0., 0., 0., false, false, false);
    assert_eq!(
        p.command(
            p.epoch(),
            r#"{"verb":"use","yaw":0,"pitch":-0.48,"slot":0}"#
        ),
        "ok"
    );
    let chest = panel(&mut p);
    assert_eq!(chest["block"], "craftverse:block:chest");
    assert_eq!(chest["slots"], json!(vec![Value::Null; 27]));
}

fn shoal_only() -> Value {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    selection
}

#[test]
fn storage_cannot_be_consumed_by_an_active_simulation() {
    for (block, system) in [
        ("shoal:block:brine", "fluid"),
        ("shoal:block:crust", "fire"),
    ] {
        let mut selection = shoal_only();
        let root = &mut selection["packages"][0];
        let file = &mut root["files"]["data/workshop.json"];
        let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
        book["blockUses"] = json!([{"block":block,"kind":"storage","slots":3}]);
        *file = json!(book.to_string());
        let mut game: Value = serde_json::from_str(root["game"].as_str().unwrap()).unwrap();
        assert!(game.as_object_mut().unwrap().remove(system).is_some());
        assert!(
            Play::open(42, false, &selection.to_string()).is_none(),
            "{system}"
        );
        selection["packages"][0]["game"] = json!(game.to_string());
        assert!(
            Play::open(42, false, &selection.to_string()).is_some(),
            "{block}"
        );
    }
}

#[test]
fn standalone_salt_brick_uses_the_declared_panel() {
    let mut selection = shoal_only();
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
            json!({"block":"shoal:block:salt_brick","kind":"storage","slots":3}),
            3,
        ),
        (
            json!({"block":"shoal:block:salt_brick","kind":"processing","station":"shoal:station:press"}),
            1,
        ),
    ] {
        book["blockUses"] = json!([binding]);
        let mut packages = selection.clone();
        if binding["kind"] == "storage" {
            // This root has no device circuit, clock or climate-dependent simulation.
            let game = &mut packages["packages"][0]["game"];
            let mut minimal: Value = serde_json::from_str(game.as_str().unwrap()).unwrap();
            for field in ["climate", "fluid", "fire", "crop", "fauna", "combat"] {
                minimal.as_object_mut().unwrap().remove(field);
            }
            *game = json!(minimal.to_string());
        }
        packages["packages"][0]["digest"] = json!(format!("shoal-panels-{slots}"));
        packages["packages"][0]["files"][file] = json!(book.to_string());
        let mut p = replay(
            packages,
            42,
            "shoal:block:crust",
            "shoal:recipe:pack",
            "shoal:item:salt_brick",
            &binding,
            slots,
        );
        assert_eq!(p.command(p.epoch(), r#""ports""#), "no");
    }
}
