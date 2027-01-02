//! The excavation and all tool changes go through survival intents.
use super::*;
use crate::table_pack_tests::{click, count, panel};
use serde_json::{Value, json};

const WORLD: &str = "local:save:shaft";
const DOWN: f32 = -1.56;

fn shaft(bag: Value) -> Play {
    enter_shaft(Play::new(42, false), bag)
}

fn enter_shaft(mut p: Play, bag: Value) -> Play {
    assert!(p.bind_world(WORLD));
    let Block([x, surface, z]) = p.actor.body.origin().0;
    let y = surface - 6;
    // Clear only headroom and two wall niches for the bench. The column
    // underfoot and the wall used for the shovel test remain natural.
    for pos in [
        [x, y, z],
        [x, y + 1, z],
        [x + 1, y + 1, z],
        [x + 1, y - 8, z],
    ] {
        let at = Block(pos);
        p.window
            .journal
            .entry(at.into())
            .or_default()
            .insert(at, None);
    }
    p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
    p.rebuild();
    p.items.backpack = serde_json::from_value(bag).unwrap();
    p
}

fn tick(p: &mut Play, steps: usize) {
    for _ in 0..steps {
        p.step(0., 0., 0., false, false, false);
    }
}

fn slot(p: &Play, name: &str) -> usize {
    p.items
        .backpack
        .iter()
        .position(|s| s.as_ref().is_some_and(|s| s.item.name() == name))
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn start_dig(p: &mut Play, pitch: f32, index: &str, steps: usize) {
    for i in 1..=steps {
        tick(p, 1);
        let event = p.request_edit(0., pitch, false, index).unwrap();
        assert_eq!(p.commit_edit(&event), "working", "step {i}");
    }
}

fn dig(p: &mut Play, pitch: f32, index: usize, name: &str, steps: usize) {
    let at = p.pick(0., pitch).unwrap().block;
    assert_eq!(p.block_name(at.0).unwrap().name(), name);
    let index = index.to_string();
    start_dig(p, pitch, &index, steps - 1);
    tick(p, 1);
    let event = p.request_edit(0., pitch, false, &index).unwrap();
    assert_eq!(p.commit_edit(&event), "ok", "{name} step {steps}");
    assert_eq!(p.commit_edit(&event), "stale");
    assert!(p.block_name(at.0).is_none());
}

fn collect(p: &mut Play, name: &str) {
    tick(p, 29);
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.item.name(), name);
    assert_eq!(drops[0].stack.count.get(), 1);
    tick(p, 1);
    assert!(p.sim.drops.is_empty());
}

fn reopen(p: &mut Play, mut q: Play) -> Play {
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()), "{key}");
    }
    assert!(q.restore_items(&p.items()));
    assert!(q.restore_player(&p.player()));
    assert!(q.bind_world(WORLD));
    q
}

fn place(p: &mut Play, name: &str) {
    tick(p, 1);
    let event = p
        .request_edit(0., 0., true, &slot(p, name).to_string())
        .unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    let at = p.pick(0., 0.).unwrap().block;
    assert_eq!(p.block_name(at.0).unwrap().name(), name);
}

fn workbench(p: &mut Play, recipes: &[&str]) {
    place(p, "crafting_table");
    let use_table = r#"{"verb":"use","yaw":0,"pitch":0,"slot":0}"#;
    assert_eq!(p.command(p.epoch(), use_table), "ok");
    for recipe in recipes {
        for action in [json!({"recipe":recipe}), json!("craft_all")] {
            let cmd = json!({"table":{"revision":panel(p)["revision"],"action":action}});
            assert_eq!(p.command(p.epoch(), &cmd.to_string()), "ok", "{recipe}");
        }
    }
    assert_eq!(p.command(p.epoch(), r#""cancel""#), "ok");
}

#[test]
fn five_logs_and_nine_natural_stones_make_a_chest_pick_and_furnace() {
    let mut p = shaft(json!([{"item":"craftverse:item:oak_log","count":5}]));
    for recipe in ["oak_planks"; 5]
        .into_iter()
        .chain(["crafting_table", "stick"])
    {
        let fill = json!({"recipe":format!("craftverse:recipe:{recipe}")});
        assert!(p.inventory_action(&fill.to_string()));
        assert!(p.inventory_action(r#""craft""#));
    }
    workbench(
        &mut p,
        &[
            "craftverse:recipe:chest",
            "craftverse:recipe:wooden_pickaxe",
        ],
    );
    dig(&mut p, 0., 8, "crafting_table", 225);
    collect(&mut p, "crafting_table");
    let pick = slot(&p, "wooden_pickaxe");
    assert_eq!(
        p.items.backpack[pick].as_ref().unwrap().durability,
        Some(59)
    );
    for n in 1..=9 {
        dig(&mut p, DOWN, pick, "stone", 69);
        collect(&mut p, "cobblestone");
        assert_eq!(
            p.items.backpack[pick].as_ref().unwrap().durability,
            Some(59 - n)
        );
        assert_eq!(count(&p, "craftverse:item:cobblestone"), n);
    }
    workbench(&mut p, &["craftverse:recipe:furnace"]);
    for (name, amount) in [
        ("oak_planks", 3),
        ("stick", 2),
        ("chest", 1),
        ("wooden_pickaxe", 1),
        ("furnace", 1),
        ("cobblestone", 1),
    ] {
        assert_eq!(
            count(&p, &format!("craftverse:item:{name}")),
            amount,
            "{name}"
        );
    }
    assert_eq!(p.items.backpack.iter().flatten().count(), 6);
    assert_eq!(p.items.workshop.life.as_ref().unwrap().xp, 0);
}

#[test]
fn crafted_stone_pick_collects_iron_but_loses_diamonds() {
    let mut p = shaft(json!([
        {"item":"craftverse:item:crafting_table","count":1},
        {"item":"craftverse:item:cobblestone","count":1},
        {"item":"craftverse:item:blackstone","count":1},
        {"item":"craftverse:item:cobbled_deepslate","count":1},
        {"item":"craftverse:item:stick","count":2}
    ]));
    workbench(&mut p, &["craftverse:recipe:stone_pickaxe"]);
    let pick = slot(&p, "pick");
    let Block([x, y, z]) = p.pick(0., DOWN).unwrap().block;
    for (height, name) in [(y, "iron_ore"), (y - 1, "diamond_ore")] {
        let ore = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        crate::flow::tests::put(&mut p, [x, height, z], Some(ore));
    }
    dig(&mut p, DOWN, pick, "iron_ore", 69);
    collect(&mut p, "raw_iron");
    dig(&mut p, DOWN, pick, "diamond_ore", 225);
    assert!(p.sim.drops.is_empty());
    let q = reopen(&mut p, Play::new(42, false));
    assert_eq!(count(&q, "craftverse:item:raw_iron"), 1);
    assert_eq!(count(&q, "craftverse:item:diamond"), 0);
    assert_eq!(
        q.items.backpack[pick].as_ref().unwrap().durability,
        Some(129)
    );
}

#[test]
fn bottles_water_soil_and_return_before_mud_brick_crafting() {
    use crate::flow::tests::put;
    let mut p = shaft(json!([
        {"item":"craftverse:item:glass","count":3},
        {"item":"craftverse:item:crafting_table","count":1},
        {"item":"craftverse:item:wheat","count":4},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":59}
    ]));
    workbench(&mut p, &["craftverse:recipe:glass_bottle"]);
    dig(&mut p, 0., 8, "crafting_table", 225);
    collect(&mut p, "crafting_table");
    assert_eq!(count(&p, "craftverse:item:glass_bottle"), 3);
    let [x, y, z] = p.actor.body.origin().0.0;
    let at = [x + 1, y + 1, z];
    let water = p.materials.liquid;
    let use_slot = |p: &mut Play, name| {
        let request = json!({"verb":"use","yaw":0,"pitch":0,"slot":slot(p,name)});
        p.command(p.epoch(), &request.to_string())
    };
    for name in ["dirt", "coarse_dirt", "rooted_dirt", "dirt"] {
        let soil = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        put(&mut p, at, Some(water));
        assert_ne!(p.pick(0., 0.).unwrap().block.0, at);
        assert_eq!(use_slot(&mut p, "glass_bottle"), "ok");
        assert_eq!(use_slot(&mut p, "glass_bottle"), "rejected");
        assert_eq!(p.world.get(Block(at)).unwrap(), Some(p.voxel(water)));
        put(&mut p, at, Some(soil));
        p.input.advance();
        assert_eq!(use_slot(&mut p, "water_bottle"), "ok");
        assert_eq!(count(&p, "craftverse:item:glass_bottle"), 3);
        let v = p.world.get(Block(at)).unwrap().unwrap();
        assert_eq!(
            p.shapes.shape(v).preview().boxes(),
            &[[0, 0, 0, 16, 14, 16]]
        );
        dig(&mut p, 0., 8, "mud", 45);
        collect(&mut p, "mud");
    }
    for recipe in ["packed_mud"; 4].into_iter().chain(["mud_bricks"]) {
        assert!(
            p.inventory_action(
                &json!({"recipe":format!("craftverse:recipe:{recipe}")}).to_string()
            ),
            "{recipe}"
        );
        assert!(p.inventory_action(r#""craft""#));
    }
    place(&mut p, "mud_bricks");
    let mut q = reopen(&mut p, Play::new(42, false));
    dig(&mut q, 0., 3, "mud_bricks", 69);
    collect(&mut q, "mud_bricks");
    assert_eq!(count(&q, "craftverse:item:mud_bricks"), 4);
    assert_eq!(count(&q, "craftverse:item:glass_bottle"), 3);
    assert_eq!(count(&q, "craftverse:item:wheat"), 0);
}

#[test]
fn clay_balls_fire_into_bricks_across_a_checkpoint() {
    let mut p = shaft(json!([
        {"item":"craftverse:item:clay","count":1},
        {"item":"craftverse:item:furnace","count":1},
        {"item":"craftverse:item:coal","count":1},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":59}
    ]));
    for pass in 0..2 {
        place(&mut p, "clay");
        dig(&mut p, 0., 8, "clay", 54);
        tick(&mut p, 30);
        assert_eq!(count(&p, "craftverse:item:clay_ball"), 4);
        if pass == 0 {
            assert!(p.inventory_action(r#"{"recipe":"craftverse:recipe:clay"}"#));
            assert!(p.inventory_action(r#""craft""#));
        }
    }
    place(&mut p, "furnace");
    let use_furnace = r#"{"verb":"use","yaw":0,"pitch":0,"slot":0}"#;
    assert_eq!(p.command(p.epoch(), use_furnace), "ok");
    for (to, name) in ["clay_ball", "coal"].into_iter().enumerate() {
        let from = slot(&p, name);
        click(&mut p, "backpack", from, false);
        click(&mut p, "grid", to, false);
    }
    crate::flow::tests::tick(&mut p, 900);
    assert_eq!(panel(&mut p)["output"]["count"], 1);
    let mut q = reopen(&mut p, Play::new(42, false));
    crate::flow::tests::tick(&mut q, 1500);
    assert_eq!(q.command(q.epoch(), use_furnace), "ok");
    let done = panel(&mut q);
    assert_eq!(
        done["output"],
        json!({"item":"craftverse:item:brick","count":4})
    );
    let take = json!({"table":{"revision":done["revision"],"action":{"quick":["output",0]}}});
    assert_eq!(q.command(q.epoch(), &take.to_string()), "ok");
    assert_eq!(q.command(q.epoch(), r#""cancel""#), "ok");
    assert!(q.inventory_action(r#"{"recipe":"craftverse:recipe:bricks"}"#));
    assert!(q.inventory_action(r#""craft""#));
    dig(&mut q, 0., 3, "furnace", 159);
    collect(&mut q, "furnace");
    place(&mut q, "bricks");
    dig(&mut q, 0., 3, "bricks", 90);
    collect(&mut q, "bricks");
    assert_eq!(count(&q, "craftverse:item:bricks"), 1);
    for name in ["clay_ball", "brick", "bulb"] {
        assert_eq!(count(&q, &format!("craftverse:item:{name}")), 0);
    }
}

#[test]
fn replacing_gravel_at_the_same_spot_can_yield_flint() {
    let mut p = shaft(json!([
        {"item":"craftverse:item:gravel","count":2},
        {"item":"craftverse:item:sand","count":4},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":59}
    ]));
    assert!(p.inventory_action(r#"{"recipe":"craftverse:recipe:sandstone"}"#));
    assert!(p.inventory_action(r#""craft""#));
    place(&mut p, "sandstone");
    dig(&mut p, 0., 2, "sandstone", 36);
    collect(&mut p, "sandstone");
    for _ in 0..64 {
        place(&mut p, "gravel");
        dig(&mut p, 0., 8, "gravel", 54);
        tick(&mut p, 30);
        if count(&p, "craftverse:item:flint") > 0 {
            break;
        }
    }
    let q = reopen(&mut p, Play::new(42, false));
    for name in ["flint", "gravel", "sandstone"] {
        assert_eq!(count(&q, &format!("craftverse:item:{name}")), 1, "{name}");
    }
}

#[test]
fn wrong_tools_leave_no_loot_and_a_last_use_still_mines_placed_rock() {
    let mut p = shaft(json!([
        {"item":"craftverse:item:spade","count":1,"durability":24},
        {"item":"craftverse:item:stone","count":1},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":2}
    ]));
    dig(&mut p, DOWN, 8, "stone", 450);
    assert!(p.sim.drops.is_empty());
    tick(&mut p, 30);
    dig(&mut p, 0., 0, "stone", 450);
    assert_eq!(p.items.backpack[0].as_ref().unwrap().durability, Some(23));
    assert!(p.sim.drops.is_empty());
    assert_eq!(count(&p, "craftverse:item:stone"), 1);
    assert_eq!(p.items.backpack.iter().flatten().count(), 3);
    assert_eq!(p.items.workshop.life.as_ref().unwrap().xp, 0);
    place(&mut p, "stone");
    dig(&mut p, 0., 2, "stone", 69);
    collect(&mut p, "cobblestone");
    assert_eq!(p.items.backpack[2].as_ref().unwrap().durability, Some(1));
    place(&mut p, "cobblestone");
    dig(&mut p, 0., 2, "cobblestone", 90);
    assert!(p.items.backpack[2].is_none());
    collect(&mut p, "cobblestone");
    assert_eq!(count(&p, "craftverse:item:cobblestone"), 1);
    assert_eq!(p.items.backpack.iter().flatten().count(), 2);
}

#[test]
fn picking_up_a_tool_in_the_selected_slot_resets_bare_hand_progress() {
    let mut p = shaft(json!([{"item":"craftverse:item:wooden_pickaxe","count":1,"durability":59}]));
    assert!(p.sim.return_drops(
        &p.instance,
        p.actor.body.origin().0,
        p.items.backpack.iter_mut(),
        p.game.climate.is_some(),
    ));
    start_dig(&mut p, DOWN, "0", 29);
    assert!(p.items.backpack[0].is_none());
    // Step 30 picks up the tool without changing slots or cancelling the input.
    dig(&mut p, DOWN, 0, "stone", 69);
    assert_eq!(p.items.backpack[0].as_ref().unwrap().durability, Some(58));
    collect(&mut p, "cobblestone");
    assert_eq!(count(&p, "craftverse:item:cobblestone"), 1);
}

#[test]
fn switching_identical_picks_restarts_mining_and_a_full_bag_leaves_one_durable_drop() {
    let pick = json!({"item":"craftverse:item:wooden_pickaxe","count":1,"durability":59});
    let mut p = shaft(json!([pick, pick]));
    let full = serde_json::from_value(json!({"item":"craftverse:item:dirt","count":64})).unwrap();
    p.items.backpack.resize(p.rules.capacity, Some(full));
    start_dig(&mut p, DOWN, "0", 68);
    dig(&mut p, DOWN, 1, "stone", 69);
    tick(&mut p, 31);
    assert_eq!(p.items.backpack[0].as_ref().unwrap().durability, Some(59));
    assert_eq!(p.items.backpack[1].as_ref().unwrap().durability, Some(58));
    assert_eq!(p.sim.drops[&p.instance].len(), 1);
    let mut q = reopen(&mut p, Play::new(42, false));
    tick(&mut q, 1);
    assert_eq!(q.items.backpack, p.items.backpack);
    assert_eq!(q.sim.drops[&q.instance].len(), 1);
    assert!(q.inventory_action(r#"{"drop":["backpack",2]}"#));
    tick(&mut q, 60);
    assert_eq!(count(&q, "craftverse:item:cobblestone"), 1);
    assert!(q.sim.drops.is_empty());
}

#[test]
fn addon_silk_tools_recover_stone_clay_and_surface_blocks() {
    let pack = craftverse_content::official_package("official");
    let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
    let tool = json!({"format":1,
        "items":[{"id":"bay:item:collector","limit":1,"durability":3},
            {"id":"bay:item:scoop","limit":1,"durability":1}],
        "recipes":[{"id":"bay:recipe:collector",
            "pattern":{"any":[{"item":"craftverse:item:stick","count":1}]},
            "output":{"item":"bay:item:collector","count":1,"durability":3}}],
        "gathering":{"tools":[{"item":"bay:item:collector","kind":"craftverse:tool_kind:mining",
            "level":1,"speed":3,"silkTouch":true},
            {"item":"bay:item:scoop","kind":"craftverse:tool_kind:shovel","level":1,"silkTouch":true}]}
    });
    let mut selection = json!({
        "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[{
            "manifest":include_str!("../../../../../tests/fixtures/packs/bay/manifest.json"),
            "digest":"bay-collector","files":{"data/workshop.json":tool.to_string()}
        },{
            "manifest":pack.manifest,"digest":pack.digest,"files":files,
            "game":include_str!("../../../../content/game.json")
        }]
    });
    let open = |s: &Value| Play::open(42, false, &s.to_string());
    let mut ice = enter_shaft(
        open(&selection).unwrap(),
        json!([
            {"item":"bay:item:collector","count":1,"durability":3},
            {"item":"craftverse:item:ice","count":1},
            {"item":"craftverse:item:packed_ice","count":1},
            {"item":"craftverse:item:blue_ice","count":1}
        ]),
    );
    for (name, steps) in [("ice", 15), ("packed_ice", 15), ("blue_ice", 84)] {
        place(&mut ice, name);
        dig(&mut ice, 0., 0, name, steps);
        collect(&mut ice, name);
    }
    let mut brittle = enter_shaft(
        open(&selection).unwrap(),
        json!([
            {"item":"bay:item:collector","count":1,"durability":2},
            {"item":"craftverse:item:brittle_ice","count":1}
        ]),
    );
    place(&mut brittle, "brittle_ice");
    let Block([x, y, z]) = brittle.pick(0., 0.).unwrap().block;
    brittle.press_surface([x, y + 1, z], 0);
    dig(&mut brittle, 0., 0, "brittle_ice", 15);
    collect(&mut brittle, "brittle_ice");
    place(&mut brittle, "brittle_ice");
    let cell = brittle.world.get(Block([x, y, z])).unwrap().unwrap();
    assert_eq!(
        brittle.materials.entries[cell.id.index() as usize]
            .state
            .properties["age"],
        "0"
    );
    // A temporary surface has no item even when the tool prevents a water replacement.
    let frost = brittle.materials.initial["craftverse:block:frosted_ice"];
    crate::flow::tests::put(&mut brittle, [x, y, z], Some(frost));
    dig(&mut brittle, 0., 0, "frosted_ice", 15);
    assert!(brittle.sim.drops.is_empty());
    assert!(brittle.sim.cycles[&brittle.instance].frost.is_empty());
    for name in ["grass_block", "mycelium", "podzol"] {
        let mut p = enter_shaft(
            open(&selection).unwrap(),
            json!([
                {"item":"bay:item:scoop","count":1,"durability":1},
                {"item":"craftverse:item:spade","count":1,"durability":1},
                {"item":format!("craftverse:item:{name}"),"count":2},
                null
            ]),
        );
        for (tool, steps, loot) in [(0, 27, name), (1, 27, "dirt"), (3, 54, "dirt")] {
            place(&mut p, name);
            dig(&mut p, 0., tool, name, steps);
            collect(&mut p, loot);
        }
        assert_eq!(count(&p, "craftverse:item:dirt"), 2);
        assert_eq!(count(&p, "bay:item:scoop"), 0);
        assert_eq!(count(&p, "craftverse:item:spade"), 0);
    }
    let mut p = enter_shaft(
        open(&selection).unwrap(),
        json!([{"item":"craftverse:item:stick","count":1},
            {"item":"bay:item:scoop","count":1,"durability":1},
            {"item":"craftverse:item:clay","count":1}]),
    );
    place(&mut p, "clay");
    dig(&mut p, 0., 1, "clay", 27);
    collect(&mut p, "clay");
    assert_eq!(count(&p, "craftverse:item:clay_ball"), 0);
    assert!(p.inventory_action(r#"{"recipe":"bay:recipe:collector"}"#));
    assert!(p.inventory_action(r#""craft""#));
    let pick = slot(&p, "collector");
    let slate = p
        .rules
        .catalog
        .item("craftverse:item:deepslate")
        .unwrap()
        .places
        .as_ref()
        .unwrap();
    for natural in [true, false] {
        let rule = p
            .rules
            .catalog
            .harvest(slate, &p.items.backpack[pick], natural)
            .unwrap();
        let drops: Vec<_> = rule.drops([0; 3], || unreachable!()).collect();
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].item.as_str(), "craftverse:item:deepslate");
        assert_eq!(drops[0].count.get(), 1);
    }
    dig(&mut p, DOWN, pick, "stone", 45);
    collect(&mut p, "stone");
    dig(&mut p, 0., pick, "stone", 45);
    collect(&mut p, "stone");
    place(&mut p, "stone");
    dig(&mut p, 0., pick, "stone", 45);
    let mut q = reopen(&mut p, open(&selection).unwrap());
    collect(&mut q, "stone");
    assert_eq!(count(&q, "craftverse:item:stone"), 2);
    assert_eq!(count(&q, "craftverse:item:cobblestone"), 0);
    assert!(q.items.backpack[pick].is_none());
    let mut enhanced = tool.clone();
    enhanced["gathering"]["tools"][0]["fortune"] = json!(3);
    let mut alternative = selection.clone();
    let mut open_tool = |book: &Value| {
        alternative["packages"][0]["files"]["data/workshop.json"] = json!(book.to_string());
        open(&alternative)
    };
    assert!(open_tool(&enhanced).is_none());
    enhanced["gathering"]["tools"][0]["silkTouch"] = json!(false);
    let p = open_tool(&enhanced).unwrap();
    let coal = p
        .rules
        .catalog
        .item("craftverse:item:coal_ore")
        .unwrap()
        .places
        .as_ref()
        .unwrap();
    let held =
        serde_json::from_value(json!({"item":"bay:item:collector","durability":3,"count":1}))
            .unwrap();
    let ore = p.rules.catalog.harvest(coal, &held, true).unwrap();
    assert_eq!(ore.experience, [0, 2]);
    assert_eq!(
        p.rules
            .catalog
            .harvest(coal, &held, false)
            .unwrap()
            .experience,
        [0, 0]
    );
    let amounts: std::collections::BTreeSet<_> = (0..128)
        .map(|x| {
            ore.drops([x, 0, 0], || unreachable!())
                .next()
                .unwrap()
                .count
                .get()
        })
        .collect();
    assert_eq!(amounts, std::collections::BTreeSet::from([1, 2, 3, 4]));
    enhanced["gathering"]["tools"][0]["fortune"] = json!(4);
    assert!(open_tool(&enhanced).is_none());
    // Both packs are selected, but the add-on must declare access to the other kind.
    selection["packages"][0]["manifest"] = json!(
        json!({
            "id":"bay","name":"Bay","type":"mod","format":1,"version":"0.1.0"
        })
        .to_string()
    );
    assert!(open(&selection).is_none());
}

#[test]
fn standalone_tool_speed_does_not_grant_loot_or_silk_access() {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let mut book: Value = serde_json::from_str(
        selection["packages"][0]["files"]["data/workshop.json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let open = |book: &Value| {
        let mut s = selection.clone();
        s["packages"][0]["files"]["data/workshop.json"] = json!(book.to_string());
        Play::open(42, false, &s.to_string())
    };
    book["gathering"]["tools"][0]["speed"] = json!(4);
    book["gathering"]["tools"][0]["silkTouch"] = json!(true);
    book["gathering"]["tools"][0]["wearOnMismatch"] = json!(false);
    book["gathering"]["harvest"][0] = json!({
        "block":"shoal:block:crust","kind":"shoal:tool_kind:mining","level":3,
        "ticks":7,"tickSteps":2,"unqualifiedTicks":13,
        "table":"shoal:loot_table:crust","silkTable":"shoal:loot_table:salt_brick",
        "chanceTable":{"percent":99,"table":"shoal:loot_table:crust"}
    });
    for (level, steps, bricks) in [(2, 8, 0), (3, 4, 1)] {
        book["gathering"]["tools"][0]["level"] = json!(level);
        let mut p = open(&book).unwrap();
        assert!(p.bind_world(WORLD));
        dig(&mut p, -1.1, 0, "crust", steps);
        let q = reopen(&mut p, open(&book).unwrap());
        assert_eq!(count(&q, "shoal:item:salt_brick"), bricks);
        assert_eq!(count(&q, "shoal:item:salt"), 0);
        assert_eq!(q.items.backpack[0].as_ref().unwrap().durability, Some(7));
        assert_eq!(q.items.workshop.life.as_ref().unwrap().xp, bricks);
    }
    for (path, bad) in [
        ("/tools/0/speed", json!(0)),
        ("/tools/0/silkTouch", json!(1)),
        ("/tools/0/wearOnMismatch", json!("yes")),
        ("/harvest/0/tickSteps", json!(0)),
        ("/harvest/0/ticks", json!(32768)),
        ("/harvest/0/unqualifiedTicks", json!(32768)),
        ("/harvest/0/level", json!(0)),
        ("/harvest/0/silkTable", json!("shoal:loot_table:missing")),
        ("/harvest/0/chanceTable/percent", json!(0)),
        ("/harvest/0/chanceTable/percent", json!(100)),
        (
            "/harvest/0/chanceTable/table",
            json!("shoal:loot_table:missing"),
        ),
    ] {
        let mut invalid = book.clone();
        *invalid["gathering"].pointer_mut(path).unwrap() = bad;
        assert!(open(&invalid).is_none(), "{path}");
    }
}

#[test]
fn horizontal_timber_survives_a_region_round_trip() {
    let mut p = shaft(json!([{"item":"craftverse:item:spruce_log","count":1}]));
    place(&mut p, "spruce_log");
    let at = p.pick(0., 0.).unwrap().block;
    let q = reopen(&mut p, Play::new(42, false));
    let v = q.world.get(at).unwrap().unwrap();
    let state = &q.materials.entries[v.id.index() as usize].state;
    assert_eq!(state.id.name(), "spruce_log");
    assert_eq!(state.properties["axis"], "x");
    assert_eq!(count(&q, "craftverse:item:spruce_log"), 0);
}

#[test]
fn hoe_lifts_one_root_and_tills_only_exposed_soil() {
    use crate::flow::tests::put;
    let mut p = shaft(json!([
        {"item":"craftverse:item:crafting_table","count":1},
        {"item":"craftverse:item:oak_planks","count":2},
        {"item":"craftverse:item:stick","count":2}
    ]));
    workbench(&mut p, &["craftverse:recipe:wooden_hoe"]);
    dig(&mut p, 0., 8, "crafting_table", 225);
    collect(&mut p, "crafting_table");
    let at = p.pick(0., 0.).unwrap().block.0;
    let above = flow::around(at)[5];
    let hoe = slot(&p, "wooden_hoe");
    let cmd = json!({"verb":"use","slot":hoe,"yaw":0,"pitch":0}).to_string();
    let use_hoe = |p: &mut Play| p.command(p.epoch(), &cmd);
    let put_soil = |p: &mut Play, name: &str| {
        let soil = p.materials.initial[format!("craftverse:block:{name}").as_str()];
        put(p, at, Some(soil));
    };
    put_soil(&mut p, "rooted_dirt");
    assert_eq!(use_hoe(&mut p), "ok");
    assert_eq!(use_hoe(&mut p), "rejected");
    let mut p = reopen(&mut p, Play::new(42, false));
    assert_eq!(p.block_name(at).unwrap().name(), "dirt");
    assert!(p.block_name(above).is_some());
    assert_eq!(use_hoe(&mut p), "rejected");
    assert_eq!(p.items.backpack[hoe].as_ref().unwrap().durability, Some(58));
    collect(&mut p, "hanging_roots");
    put(&mut p, above, None);
    for (source, result) in [
        ("coarse_dirt", "dirt"),
        ("dirt", "farmland"),
        ("grass_block", "farmland"),
        ("dirt_path", "farmland"),
    ] {
        put_soil(&mut p, source);
        assert_eq!(use_hoe(&mut p), "ok", "{source}");
        assert_eq!(p.block_name(at).unwrap().name(), result);
        tick(&mut p, 1);
    }
    assert_eq!(p.items.backpack[hoe].as_ref().unwrap().durability, Some(54));
    let mut p = reopen(&mut p, Play::new(42, false));
    assert_eq!(count(&p, "craftverse:item:hanging_roots"), 1);
    let plant = p.materials.initial["craftverse:block:wheat"];
    put(&mut p, above, Some(plant));
    p.plant(Block(above), Some(p.voxel(plant)));
    dig(&mut p, 0., 8, "farmland", 54);
    assert!(p.block_name(above).is_none());
    let drops: BTreeSet<_> = p.sim.drops[&p.instance]
        .iter()
        .map(|d| d.stack.item.name())
        .collect();
    assert_eq!(drops, BTreeSet::from(["dirt", "wheat_seeds"]));
}

#[test]
fn axe_strips_in_place_then_mines_the_saved_horizontal_log() {
    let mut p = shaft(json!([
        {"item":"craftverse:item:oak_log","count":1},
        {"item":"craftverse:item:wooden_axe","count":1,"durability":2},
        {"item":"craftverse:item:wooden_pickaxe","count":1,"durability":59}
    ]));
    place(&mut p, "oak_log");
    let at = p.pick(0., 0.).unwrap().block;
    let use_tool = |p: &mut Play, slot: usize| {
        p.command(
            p.epoch(),
            &json!({"verb":"use","slot":slot,"yaw":0,"pitch":0}).to_string(),
        )
    };
    assert_eq!(use_tool(&mut p, 1), "rejected");
    tick(&mut p, 1);
    let before = p.items();
    assert_eq!(use_tool(&mut p, 2), "pass");
    for rights in [
        Permissions {
            dig: false,
            ..Permissions::LOCAL
        },
        Permissions {
            place: false,
            ..Permissions::LOCAL
        },
        Permissions {
            use_items: false,
            ..Permissions::LOCAL
        },
    ] {
        p.set_permissions(rights);
        assert_eq!(use_tool(&mut p, 1), "rejected");
        assert_eq!(p.block_name(at.0).unwrap().name(), "oak_log");
        assert_eq!(p.items(), before);
    }
    p.set_permissions(Permissions::LOCAL);
    assert_eq!(use_tool(&mut p, 1), "ok");
    tick(&mut p, 1);
    assert_eq!(use_tool(&mut p, 1), "pass");
    assert!(p.sim.drops.is_empty());
    let mut q = reopen(&mut p, Play::new(42, false));
    let v = q.world.get(at).unwrap().unwrap();
    let state = &q.materials.entries[v.id.index() as usize].state;
    assert_eq!(state.id.name(), "stripped_oak_log");
    assert_eq!(state.properties["axis"], "x");
    assert_eq!(q.items.backpack[1].as_ref().unwrap().durability, Some(1));
    dig(&mut q, 0., 1, "stripped_oak_log", 90);
    assert!(q.items.backpack[1].is_none());
    collect(&mut q, "stripped_oak_log");
    assert_eq!(count(&q, "craftverse:item:stripped_oak_log"), 1);
    assert_eq!(count(&q, "craftverse:item:oak_log"), 0);
}

#[test]
fn standalone_chisel_transforms_a_natural_block_without_loot() {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let files = &mut selection["packages"][0]["files"];
    let mut result: Value =
        serde_json::from_str(files["data/blocks/crust.json"].as_str().unwrap()).unwrap();
    result["id"] = json!("shoal:block:cut_crust");
    result["definition"]["color"] = json!([55, 122, 209]);
    files["data/blocks/cut_crust.json"] = json!(result.to_string());
    let book: Value = serde_json::from_str(files["data/workshop.json"].as_str().unwrap()).unwrap();
    let rule = json!({"block":"shoal:block:crust","result":"shoal:block:cut_crust","kind":"shoal:tool_kind:mining","wear":3});
    let open = |rules: Value| {
        let mut s = selection.clone();
        let mut b = book.clone();
        b["gathering"]["transforms"] = rules;
        s["packages"][0]["files"]["data/workshop.json"] = json!(b.to_string());
        Play::open(42, false, &s.to_string())
    };
    let mut p = open(json!([rule])).unwrap();
    assert!(p.bind_world(WORLD));
    let at = p.pick(0., -1.1).unwrap().block;
    assert_eq!(p.block_name(at.0).unwrap().name(), "crust");
    assert_eq!(
        p.command(p.epoch(), r#"{"verb":"use","yaw":0,"pitch":-1.1,"slot":0}"#),
        "ok"
    );
    let q = reopen(&mut p, open(json!([rule])).unwrap());
    assert_eq!(
        q.block_name(at.0).unwrap().as_str(),
        "shoal:block:cut_crust"
    );
    assert_eq!(q.items.backpack[0].as_ref().unwrap().durability, Some(5));
    assert!(q.sim.drops.is_empty());
    let mut chipped = rule.clone();
    chipped["resetState"] = json!(true);
    chipped["clearAbove"] = json!(true);
    chipped["drop"] = json!({"item":"shoal:item:salt","count":1});
    let start = || open(json!([chipped])).unwrap();
    let mut p = start();
    assert!(p.bind_world(WORLD));
    assert_eq!(
        p.command(p.epoch(), r#"{"verb":"use","yaw":0,"pitch":-1.1,"slot":0}"#),
        "ok"
    );
    let q = reopen(&mut p, start());
    assert_eq!(q.block_name(at.0).unwrap().name(), "cut_crust");
    let drops = &q.sim.drops[&q.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.item.as_str(), "shoal:item:salt");
    assert!(open(json!([rule, rule])).is_none());
    for (field, value) in [
        ("drop", json!({"item":"shoal:item:salt","count":9})),
        ("wear", json!(0)),
        ("kind", json!("shoal:tool_kind:none")),
        ("block", json!("craftverse:block:oak_log")),
        ("result", json!("shoal:block:missing")),
        ("result", json!("shoal:block:crust")),
        ("result", json!("shoal:block:crate")),
        ("result", json!("shoal:block:salt_brick")),
    ] {
        let mut bad = rule.clone();
        bad[field] = value;
        assert!(open(json!([bad])).is_none(), "{field}");
    }
}

#[test]
fn addon_uses_a_dependency_tool_kind_to_strip_an_oriented_beam() {
    let pack = craftverse_content::official_package("official");
    let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
    let states = ["x", "y", "z"].map(|axis| json!({"properties":{"axis":axis},"brightness":0}));
    let beam = |id: &str| {
        json!({"id":id,"name":"Beam","definition":{
            "model":"cube","collision":"full","queue":"opaque","color":[110,70,20],
            "initial":{"axis":"y"},"states":states
        }})
        .to_string()
    };
    let book = json!({"format":1,"items":[{"id":"bay:item:beam","limit":64,
        "places":{"id":"bay:block:beam","properties":{"axis":"y"}}}],
        "recipes":[{"id":"bay:recipe:beam","pattern":{"any":[{"item":"craftverse:item:stick","count":1}]},
        "output":{"item":"bay:item:beam","count":1}}],
        "gathering":{"transforms":[
            {"block":"bay:block:beam","result":"bay:block:cut_beam","kind":"craftverse:tool_kind:axe","wear":2},
            {"block":"bay:block:beam","result":"bay:block:cut_beam","kind":"craftverse:tool_kind:hoe","wear":1,
             "resetState":true,"clearAbove":true,"drop":{"item":"craftverse:item:stick","count":1}}
        ]}
    });
    let mut selection = json!({"root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[{
        "manifest":include_str!("../../../../../tests/fixtures/packs/bay/manifest.json"),
        "digest":"bay-beams","files":{"data/workshop.json":book.to_string(),
            "data/blocks/beam.json":beam("bay:block:beam"),"data/blocks/cut_beam.json":beam("bay:block:cut_beam")}
    },{"manifest":pack.manifest,"digest":pack.digest,"files":files,"game":include_str!("../../../../content/game.json")}]});
    let open = |s: &Value| Play::open(42, false, &s.to_string());
    let mut p = enter_shaft(
        open(&selection).unwrap(),
        json!([
            {"item":"craftverse:item:stick","count":1},
            {"item":"craftverse:item:wooden_axe","count":1,"durability":59}
        ]),
    );
    assert!(p.inventory_action(r#"{"recipe":"bay:recipe:beam"}"#));
    assert!(p.inventory_action(r#""craft""#));
    place(&mut p, "beam");
    tick(&mut p, 1);
    assert_eq!(
        p.command(p.epoch(), r#"{"verb":"use","yaw":0,"pitch":0,"slot":1}"#),
        "ok"
    );
    let q = reopen(&mut p, open(&selection).unwrap());
    let at = q.pick(0., 0.).unwrap().block;
    let v = q.world.get(at).unwrap().unwrap();
    let state = &q.materials.entries[v.id.index() as usize].state;
    assert_eq!(state.id.as_str(), "bay:block:cut_beam");
    assert_eq!(state.properties["axis"], "x");
    assert_eq!(q.items.backpack[1].as_ref().unwrap().durability, Some(57));
    let mut p = enter_shaft(
        open(&selection).unwrap(),
        json!([
            {"item":"bay:item:beam","count":1},
            {"item":"craftverse:item:wooden_hoe","count":1,"durability":1}
        ]),
    );
    place(&mut p, "beam");
    tick(&mut p, 1);
    let use_hoe = r#"{"verb":"use","yaw":0,"pitch":0,"slot":1}"#;
    assert_eq!(p.command(p.epoch(), use_hoe), "rejected");
    crate::flow::tests::put(&mut p, flow::around(at.0)[5], None);
    assert_eq!(p.command(p.epoch(), use_hoe), "ok");
    let q = reopen(&mut p, open(&selection).unwrap());
    let v = q.world.get(at).unwrap().unwrap();
    let state = &q.materials.entries[v.id.index() as usize].state;
    assert_eq!(state.id.as_str(), "bay:block:cut_beam");
    assert_eq!(state.properties["axis"], "y");
    assert!(q.items.backpack[1].is_none());
    assert_eq!(q.sim.drops[&q.instance][0].stack.item.name(), "stick");
    selection["packages"][0]["manifest"] = json!(
        json!({"id":"bay","name":"Bay","type":"mod","format":1,"version":"0.1.0"}).to_string()
    );
    assert!(open(&selection).is_none());
}

#[test]
fn bucket_recipe_consumes_three_ingots_at_a_workbench() {
    let mut p = shaft(
        json!([{"item":"craftverse:item:iron_ingot","count":3},{"item":"craftverse:item:crafting_table","count":1}]),
    );
    assert!(!p.inventory_action(r#"{"recipe":"craftverse:recipe:bucket"}"#));
    workbench(&mut p, &["craftverse:recipe:bucket"]);
    assert_eq!(count(&p, "craftverse:item:bucket"), 1);
    assert_eq!(count(&p, "craftverse:item:iron_ingot"), 0);
}

#[test]
fn ice_compression_uses_nine_of_each_material() {
    let mut p = shaft(
        json!([{"item":"craftverse:item:crafting_table","count":1},{"item":"craftverse:item:ice","count":9},{"item":"craftverse:item:packed_ice","count":8}]),
    );
    workbench(
        &mut p,
        &["craftverse:recipe:packed_ice", "craftverse:recipe:blue_ice"],
    );
    assert_eq!(count(&p, "craftverse:item:ice"), 0);
    assert_eq!(count(&p, "craftverse:item:packed_ice"), 0);
    assert_eq!(count(&p, "craftverse:item:blue_ice"), 1);
}

#[test]
fn powder_snow_boot_recipe_uses_four_leather_and_equips_on_feet() {
    let mut p = shaft(
        json!([{"item":"craftverse:item:crafting_table","count":1},{"item":"craftverse:item:leather","count":4}]),
    );
    workbench(&mut p, &["craftverse:recipe:leather_boots"]);
    assert_eq!(count(&p, "craftverse:item:leather"), 0);
    let boots = slot(&p, "leather_boots");
    assert!(p.inventory_action(&json!({"equip":boots}).to_string()));
    assert!(p.insulated_feet());
}
