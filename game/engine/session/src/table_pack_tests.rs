//! Exercise scoped recipes through the same survival inputs in both package configurations.
use super::*;
use serde_json::{Value, json};

const SAVE: &str = "local:save:tables";
const USE: &str = r#"{"verb":"use","yaw":0,"pitch":-1.1,"slot":0}"#;
const BOOK: &str = r#""table_book""#;

fn command(p: &mut Play, action: Value) -> String {
    p.command(p.epoch(), &action.to_string())
}

pub(super) fn panel(p: &mut Play) -> Value {
    serde_json::from_str(&command(p, json!("block_panel"))).unwrap()
}

fn operate(p: &mut Play, action: Value) -> String {
    let revision = panel(p)["revision"].as_u64().unwrap();
    command(p, json!({"table":{"revision":revision,"action":action}}))
}

pub(super) fn click(p: &mut Play, group: &str, i: usize, right: bool) {
    assert_eq!(
        operate(p, json!({"click":{"slot":[group,i],"right":right}})),
        "ok"
    );
}

fn restore(p: &mut Play, q: &mut Play) {
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert!(q.restore_player(&p.player()));
    assert!(q.restore_items(&p.items()));
    assert!(q.bind_world(SAVE));
}

fn slot(p: &Play, item: &str) -> usize {
    p.items
        .backpack
        .iter()
        .position(|s| s.as_ref().is_some_and(|s| s.item.as_str() == item))
        .unwrap()
}

pub(super) fn count(p: &Play, item: &str) -> u16 {
    p.items
        .backpack
        .iter()
        .flatten()
        .filter(|s| s.item.as_str() == item)
        .map(|s| s.count.get())
        .sum()
}

fn place(p: &mut Play, source: &str, recipe: &str, item: &str) {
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
    assert_eq!(command(p, json!({"recipe":recipe})), "ok");
    assert_eq!(command(p, json!("craft")), "ok");
    p.step(0., 0., 0., false, false, false);
    let index = slot(p, item).to_string();
    let event = p.request_edit(0., -1.1, true, &index).unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    assert_eq!(p.pick(0., -1.1).unwrap().block, at);
}

fn produce(p: &mut Play, mut q: Play, recipe: &str, other: &str, output: &str) {
    let preview = json!({"table_preview":recipe}).to_string();
    let craft = json!({"table_craft":recipe}).to_string();
    let denied = |p: &mut Play| {
        let before = p.items();
        for action in [BOOK, &preview, &craft] {
            assert_eq!(p.command(p.epoch(), action), "rejected");
        }
        assert_eq!(p.items(), before);
    };
    denied(p);
    let before = p.items();
    let personal: Value = serde_json::from_str(&command(p, json!("recipe_book"))).unwrap();
    assert!(
        personal
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["id"] != recipe)
    );
    assert_eq!(command(p, json!({"recipe":recipe})), "rejected");
    assert_eq!(p.command(p.epoch(), USE), "ok");
    let book: Value = serde_json::from_str(&p.command(p.epoch(), BOOK)).unwrap();
    let entries = book.as_array().unwrap();
    assert!(
        entries
            .iter()
            .all(|r| r["id"] != other && r["inputs"].as_array().unwrap().len() == 9)
    );
    let entry = entries.iter().find(|r| r["id"] == recipe).unwrap();
    assert_eq!(entry["available"], true);
    assert_eq!(entry["output"]["item"], output);
    assert_eq!(command(p, json!({"recipe":recipe})), "rejected");
    assert_eq!(command(p, json!({"table_preview":other})), "rejected");
    assert_eq!(command(p, json!({"table_craft":other})), "rejected");
    assert_eq!(p.command(0, &craft), "stale");
    let view: Value = serde_json::from_str(&p.command(p.epoch(), &preview)).unwrap();
    assert_eq!(view["output"], entry["output"]);
    let cells = view["slots"].as_array().unwrap();
    assert_eq!(cells.len(), 9);
    for (stack, need) in cells.iter().zip(entry["inputs"].as_array().unwrap()) {
        if need.is_null() {
            assert!(stack.is_null());
        } else {
            assert_eq!(stack["count"], need["count"]);
            assert!(need["items"].as_array().unwrap().contains(&stack["item"]));
        }
    }
    assert_eq!(p.items(), before);
    p.set_permissions(Permissions {
        use_items: false,
        ..Permissions::LOCAL
    });
    denied(p);
    p.set_permissions(Permissions::LOCAL);
    denied(p);
    assert_eq!(p.command(p.epoch(), USE), "ok");
    let old = count(p, output);
    assert_eq!(p.command(p.epoch(), &craft), "ok");
    assert_eq!(count(p, output), old + 1);
    // Reopening restores the paid output, not the grant or the consumed inputs.
    restore(p, &mut q);
    assert_eq!(q.items.backpack, p.items.backpack);
    denied(&mut q);
    assert_eq!(q.command(q.epoch(), USE), "ok");
    let after = q.items();
    let book: Value = serde_json::from_str(&q.command(q.epoch(), BOOK)).unwrap();
    let entry = book
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == recipe)
        .unwrap();
    assert_eq!(entry["available"], false);
    assert_eq!(q.command(q.epoch(), &preview), "rejected");
    assert_eq!(q.command(q.epoch(), &craft), "rejected");
    assert_eq!(q.items(), after);
}

#[test]
fn addon_reuses_one_shape_at_two_different_tables() {
    let mut book: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/packs/bay/data/workshop.json"
    ))
    .unwrap();
    book["blockUses"] = json!([{"block":"bay:block:brick","kind":"crafting"}]);
    book["gathering"] = json!({
        "tables":[{"id":"bay:loot_table:brick","drops":[
            {"stack":{"item":"craftverse:item:stone","count":1}},
            {"stack":{"item":"craftverse:item:dirt","count":1}},
            {"stack":{"item":"craftverse:item:oak_planks","count":4}},
            {"stack":{"item":"craftverse:item:sand","count":2}}
        ]}],
        "harvest":[{"block":"bay:block:brick","ticks":2,"table":"bay:loot_table:brick"}]
    });
    let sand = "craftverse:item:sand";
    let brick = "bay:recipe:brick";
    let glass = "bay:recipe:glass";
    for (id, table, output) in [
        (brick, "bay:block:brick", "bay:item:brick"),
        (
            glass,
            "craftverse:block:crafting_table",
            "craftverse:item:glass",
        ),
    ] {
        book["recipes"].as_array_mut().unwrap().push(json!({
            "id":id,"workbench":table,"pattern":{"any":[{"item":sand,"count":1}]},
            "output":{"item":output,"count":1}
        }));
    }
    let terrain = json!({"version":1,"requires":["craftverse"],"biomes":[{
        "id":"bay:biome:strand","targets":["craftverse:dimension:surface"],
        "habitat":"Any","weight":1,"priority":10,"paint":{"top":"bay:block:brick"}
    }]});
    let addon = json!({
        "manifest":include_str!("../../../../tests/fixtures/packs/bay/manifest.json"),
        "digest":"bay-tables",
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
    let pack = craftverse_content::official_package("official-tables");
    let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
    let selection = json!({
        "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[addon,{
            "manifest":pack.manifest,"digest":pack.digest,"files":files,
            "game":include_str!("../../../content/game.json")
        }]
    })
    .to_string();
    let open = || Play::open(4, false, &selection).unwrap();
    let polish = "bay:recipe:polish";
    let bench = "craftverse:recipe:crafting_table";
    for (base, spare, item, allowed, forbidden, output) in [
        (
            polish,
            bench,
            "bay:item:brick",
            brick,
            glass,
            "bay:item:brick",
        ),
        (
            bench,
            polish,
            "craftverse:item:crafting_table",
            glass,
            brick,
            "craftverse:item:glass",
        ),
    ] {
        let mut p = open();
        place(&mut p, "bay:block:brick", base, item);
        // A manual one-cell placement must not bypass the scoped recipe book.
        let i = slot(&p, sand);
        assert_eq!(
            command(
                &mut p,
                json!({"move":{"from":["backpack",i],"to":["grid",3],"one":true}})
            ),
            "ok"
        );
        let view: Value = serde_json::from_str(&p.inventory_view()).unwrap();
        assert!(view["output"].is_null());
        assert_eq!(command(&mut p, json!("craft")), "rejected");
        assert_eq!(command(&mut p, json!("cleargrid")), "ok");
        // The same manually occupied ninth cell gives a different result on
        // each bench. Neither the book nor the old shortcut may cross scopes.
        assert_eq!(p.command(p.epoch(), USE), "ok");
        let i = slot(&p, sand);
        click(&mut p, "backpack", i, false);
        click(&mut p, "grid", 8, false);
        let filled = panel(&mut p);
        assert_eq!(filled["output"]["item"], output);
        assert_eq!(count(&p, sand), 0);
        let book: Value = serde_json::from_str(&p.command(p.epoch(), BOOK)).unwrap();
        assert!(
            book.as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == allowed && r["available"] == true)
        );
        assert_eq!(operate(&mut p, json!({"recipe":forbidden})), "rejected");
        // The unused drops still suffice to make another table or brick.
        assert_eq!(command(&mut p, json!({"table_craft":spare})), "rejected");
        assert_eq!(panel(&mut p), filled);
        assert_eq!(operate(&mut p, json!({"quick":["grid",8]})), "ok");
        assert!(panel(&mut p)["output"].is_null());
        assert_eq!(count(&p, sand), 2);
        assert_eq!(operate(&mut p, json!({"recipe":allowed})), "ok");
        assert_eq!(panel(&mut p)["output"]["item"], output);
        assert_eq!(count(&p, sand), 1);
        // Top up the book's single portion, take one item to the cursor and
        // close with one unspent ingredient still on the bench.
        let remaining = slot(&p, sand);
        click(&mut p, "backpack", remaining, false);
        click(&mut p, "grid", 0, false);
        assert_eq!(count(&p, sand), 0);
        assert_eq!(operate(&mut p, json!("craft")), "ok");
        let paid = panel(&mut p);
        assert_eq!(paid["cursor"], json!({"item":output,"count":1}));
        assert_eq!(paid["slots"][0], json!({"item":sand,"count":1}));
        assert_eq!(paid["output"]["item"], output);
        assert_eq!(command(&mut p, json!("cancel")), "ok");
        assert_eq!(count(&p, sand), 1);
        assert_eq!(count(&p, output), 1);
        produce(&mut p, open(), allowed, forbidden, output);
        assert_eq!(count(&p, sand), 0);
        assert_eq!(count(&p, output), 2);
    }
}

fn standalone_pair() -> (Play, Play) {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let root = &mut selection["packages"][0];
    root["digest"] = json!("shoal-table");
    let file = &mut root["files"]["data/workshop.json"];
    let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
    book["blockUses"] = json!([{"block":"shoal:block:salt_brick","kind":"crafting"}]);
    book["starts"][0]["capacity"] = json!(4);
    book["recipes"][0]["remainder"]["count"] = json!(2);
    book["gathering"]["tables"][0]["drops"]
        .as_array_mut()
        .unwrap()
        .push(json!({"stack":{"item":"shoal:item:carrots","count":9}}));
    let mut shape = vec![json!({"item":"shoal:item:carrots","count":1}); 8];
    shape.push(json!({"item":"shoal:item:wrap","count":1}));
    book["recipes"].as_array_mut().unwrap().push(json!({
        "id":"shoal:recipe:bundle","pattern":{"fixed":shape},
        "output":{"item":"shoal:item:carrots_seeds","count":1},
        "remainder":{"item":"shoal:item:salt","count":1}
    }));
    *file = json!(book.to_string());
    let selection = selection.to_string();
    let open = || Play::open(42, false, &selection).unwrap();
    let mut p = open();
    place(
        &mut p,
        "shoal:block:crust",
        "shoal:recipe:pack",
        "shoal:item:salt_brick",
    );
    (p, open())
}

#[test]
fn standalone_ninth_ingredient_is_the_personal_recipe_remainder() {
    let (mut p, restored) = standalone_pair();
    assert_eq!(count(&p, "shoal:item:salt"), 0);
    assert_eq!(count(&p, "shoal:item:wrap"), 2);
    // Chisel, carrots and wrappers occupy three of the four slots even after
    // filling all nine cells. The product would fit but its salt would not.
    let recipe = "shoal:recipe:bundle";
    assert_eq!(p.command(p.epoch(), USE), "ok");
    let before = p.items();
    let planned: Value =
        serde_json::from_str(&command(&mut p, json!({"table_preview":recipe}))).unwrap();
    assert_eq!(planned["slots"][8]["item"], "shoal:item:wrap");
    assert_eq!(command(&mut p, json!({"table_craft":recipe})), "rejected");
    assert_eq!(p.items(), before);
    assert_eq!(command(&mut p, json!("cancel")), "ok");
    let chisel = slot(&p, "shoal:item:chisel");
    assert_eq!(command(&mut p, json!({"drop":["backpack",chisel]})), "ok");
    produce(
        &mut p,
        restored,
        recipe,
        "shoal:recipe:unknown",
        "shoal:item:carrots_seeds",
    );
    assert_eq!(count(&p, "shoal:item:carrots"), 1);
    assert_eq!(count(&p, "shoal:item:wrap"), 1);
    assert_eq!(count(&p, "shoal:item:salt"), 1);
}

#[test]
fn standalone_manual_grid_survives_a_checkpoint_and_reserves_remainders() {
    let (mut p, mut restored) = standalone_pair();
    let carrots = "shoal:item:carrots";
    let wrap = "shoal:item:wrap";
    let seeds = "shoal:item:carrots_seeds";
    let salt = "shoal:item:salt";
    assert_eq!(p.command(p.epoch(), USE), "ok");
    let food = slot(&p, carrots);
    click(&mut p, "backpack", food, false);
    let slots = (0..8).map(|i| json!(["grid", i])).collect::<Vec<_>>();
    assert_eq!(
        operate(&mut p, json!({"spread":{"slots":slots,"right":true}})),
        "ok"
    );
    click(&mut p, "backpack", food, false);
    let packaging = slot(&p, wrap);
    click(&mut p, "backpack", packaging, false);
    click(&mut p, "grid", 8, true);
    let filled = panel(&mut p);
    assert_eq!(filled["cursor"], json!({"item":wrap,"count":1}));
    assert_eq!(filled["slots"][8], filled["cursor"]);
    assert_eq!(filled["output"]["item"], seeds);
    assert_eq!(count(&p, wrap), 0);
    assert_eq!(count(&p, carrots), 1);

    // Save with both the cursor and the ninth cell occupied. Reopening returns
    // both, without mutating the still-open session or paying out its preview.
    restore(&mut p, &mut restored);
    assert_eq!(panel(&mut p), filled);
    assert!(panel(&mut restored).is_null());
    for _ in 0..2 {
        assert_eq!(restored.command(restored.epoch(), USE), "ok");
        let empty = panel(&mut restored);
        assert!(empty["cursor"].is_null());
        assert_eq!(empty["slots"], json!(vec![Value::Null; 9]));
        assert_eq!(command(&mut restored, json!("cancel")), "ok");
        assert_eq!(count(&restored, carrots), 9);
        assert_eq!(count(&restored, wrap), 2);
        assert_eq!(count(&restored, seeds), 0);
        assert_eq!(count(&restored, salt), 0);
    }

    // The wrapper in hand cannot be overwritten by the result. With the
    // wrapper put away there is room for salt, but not both salt and seeds.
    assert_eq!(operate(&mut p, json!("craft")), "rejected");
    assert_eq!(panel(&mut p), filled);
    click(&mut p, "backpack", packaging, false);
    let ready = panel(&mut p);
    assert_eq!(operate(&mut p, json!("craft_all")), "rejected");
    assert_eq!(panel(&mut p), ready);
    assert_eq!(operate(&mut p, json!("craft")), "ok");
    let crafted = panel(&mut p);
    assert_eq!(crafted["cursor"], json!({"item":seeds,"count":1}));
    assert!(crafted["output"].is_null());
    assert_eq!(crafted["slots"], json!(vec![Value::Null; 9]));
    assert_eq!(count(&p, carrots), 1);
    assert_eq!(count(&p, wrap), 1);
    assert_eq!(count(&p, salt), 1);
    assert_eq!(count(&p, seeds), 0);
    assert_eq!(operate(&mut p, json!("craft")), "rejected");
    assert_eq!(panel(&mut p), crafted);
}
