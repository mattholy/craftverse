use super::*;
use serde_json::json;

const SEED: u64 = 42;
const WORLD: &str = "local:save:timber";
const PITCH: f32 = -0.48;

fn tick(p: &mut Play, steps: usize) {
    for _ in 0..steps {
        p.step(0., 0., 0., false, false, false);
    }
}

fn reopen(p: &mut Play) -> Play {
    let mut q = Play::new(p.seed, false);
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()), "{key}");
    }
    assert!(q.restore_items(&p.items()));
    assert!(q.restore_player(&p.player()));
    assert!(q.bind_world(WORLD));
    assert_eq!(q.items(), p.items());
    q
}

fn count(p: &Play, name: &str) -> u16 {
    p.items
        .backpack
        .iter()
        .flatten()
        .filter(|s| s.item.name() == name)
        .map(|s| s.count.get())
        .sum()
}

fn make(p: &mut Play, id: &str, amount: u16) {
    let name = id.rsplit(':').next().unwrap();
    let recipe = json!({"recipe":id});
    assert_eq!(p.command(p.epoch(), &recipe.to_string()), "ok", "{name}");
    assert_eq!(p.command(p.epoch(), r#""craft""#), "ok");
    assert_eq!(count(p, name), amount, "{name}");
}

fn mine(p: &mut Play, yaw: f32, at: Block, ticks: usize) {
    assert_eq!(p.pick(yaw, PITCH).unwrap().block, at);
    for i in 1..=ticks {
        tick(p, 1);
        let request = p.request_edit(yaw, PITCH, false, "8").unwrap();
        let result = p.commit_edit(&request);
        assert_eq!(
            result,
            if i == ticks { "ok" } else { "working" },
            "dig step {i}"
        );
        assert_eq!(p.commit_edit(&request), "stale");
    }
    assert_eq!(p.world.get(at).unwrap(), None);
}

fn place(p: &mut Play, yaw: f32, at: Block, name: &str) {
    // Use the top of the stump to place in the gap left by harvesting.
    let index = p
        .items
        .backpack
        .iter()
        .position(|s| s.as_ref().is_some_and(|v| v.item.name() == name))
        .unwrap();
    let before = count(p, name);
    tick(p, 1);
    let request = p
        .request_edit(yaw, PITCH, true, &index.to_string())
        .unwrap();
    assert_eq!(p.commit_edit(&request), "ok");
    assert_eq!(p.commit_edit(&request), "stale");
    assert_eq!(p.block_name(at.0).unwrap().name(), name);
    assert_eq!(count(p, name), before - 1);
}

fn collect(p: &mut Play, at: Block, name: &str) {
    let before = count(p, name);
    let drop = &p.sim.drops[&p.instance];
    assert_eq!(drop.len(), 1);
    assert_eq!(drop[0].at, at.0);
    assert_eq!(drop[0].stack.item.name(), name);
    assert_eq!(drop[0].stack.count.get(), 1);
    tick(p, 29);
    assert_eq!(count(p, name), before);
    tick(p, 1);
    assert_eq!(count(p, name), before + 1);
    assert!(p.sim.drops.get(&p.instance).is_none_or(Vec::is_empty));
}

// The two browser routes start at spawn, hold forward until blocked, then release.
// Other trees were located near the biome witnesses in the terrain atlas fixture.
// Only the starting pose is supplied there. No blocks or items are injected.
fn beside_trunk(seed: u64, feet: Option<[i64; 3]>, yaw: f32, species: &str) -> (Play, Block) {
    let mut play = Play::new(seed, false);
    assert!(play.bind_world(WORLD));
    assert!(play.items.backpack.iter().all(Option::is_none));
    if let Some(feet) = feet {
        play.actor.body = play.game.actor.body(Block(feet)).unwrap();
        play.rebuild();
    } else {
        for _ in 0..300 {
            play.stream();
            play.step(yaw, 0., 100., false, false, false);
        }
    }
    let at = play.pick(yaw, PITCH).unwrap().block;
    assert_eq!(
        play.block_name(at.0).unwrap().name(),
        format!("{species}_log")
    );
    (play, at)
}

#[test]
fn natural_logs_become_placeable_planks_and_workbenches() {
    use std::f32::consts::{FRAC_PI_2, PI};
    for (species, seed, feet, yaw) in [
        ("oak", 8522, None, 0.),
        ("spruce", 785, None, 0.),
        ("acacia", SEED, Some([17992, 163, -15513]), -FRAC_PI_2),
        ("birch", SEED, Some([-9528, 89, -15861]), 0.),
        ("cherry", SEED, Some([-7223, 77, -16072]), PI),
        ("dark_oak", SEED, Some([-11133, 230, -15831]), 0.),
        ("jungle", SEED, Some([-9485, 82, -16172]), -FRAC_PI_2),
        ("mangrove", SEED, Some([23898, 10, -16760]), FRAC_PI_2),
        ("pale_oak", SEED, Some([-11818, 110, -16023]), 0.),
    ] {
        let (mut p, at) = beside_trunk(seed, feet, yaw, species);
        let log = format!("{species}_log");
        let planks = format!("{species}_planks");

        mine(&mut p, yaw, at, 180);
        assert_eq!(count(&p, &log), 0);
        collect(&mut p, at, &log);
        make(&mut p, &format!("craftverse:recipe:{planks}"), 4);
        assert_eq!(count(&p, &log), 0);
        place(&mut p, yaw, at, &planks);
        let before = p.items();
        assert!(!p.inventory_action(r#"{"recipe":"craftverse:recipe:crafting_table"}"#));
        assert_eq!(p.items(), before);
        mine(&mut p, yaw, at, 180);
        collect(&mut p, at, &planks);
        make(&mut p, "craftverse:recipe:crafting_table", 1);
        assert_eq!(count(&p, &planks), 0);
        place(&mut p, yaw, at, "crafting_table");

        let mut restored = reopen(&mut p);
        assert_eq!(
            restored.block_name(at.0).unwrap().as_str(),
            "craftverse:block:crafting_table"
        );
        assert!(restored.items.backpack.iter().all(Option::is_none));
        assert!(restored.sim.drops.is_empty());
        mine(&mut restored, yaw, at, 225);
        collect(&mut restored, at, "crafting_table");
    }
}

#[test]
fn mixed_planks_fill_the_same_workbench_recipe() {
    let mut play = Play::new(SEED, false);
    assert!(play.bind_world(WORLD));
    // Move between two natural samples, keeping the same survival inventory.
    for (species, feet) in [
        ("birch", [-9528, 89, -15861]),
        ("dark_oak", [-11133, 230, -15831]),
    ] {
        play.actor.body = play.game.actor.body(Block(feet)).unwrap();
        play.rebuild();
        let at = play.pick(0., PITCH).unwrap().block;
        mine(&mut play, 0., at, 180);
        collect(&mut play, at, &format!("{species}_log"));
        make(&mut play, &format!("craftverse:recipe:{species}_planks"), 4);
    }
    for i in 0..4 {
        let move_one = json!({"move":{"from":["backpack", i%2],"to":["grid",i],"one":true}});
        assert!(play.inventory_action(&move_one.to_string()));
    }
    assert!(play.inventory_action(r#""craft""#));
    assert!(!play.inventory_action(r#""craft""#));
    assert_eq!(count(&play, "crafting_table"), 1);
    assert_eq!(count(&play, "birch_planks"), 2);
    assert_eq!(count(&play, "dark_oak_planks"), 2);
    let mut q = reopen(&mut play);
    make(&mut q, "craftverse:recipe:crafting_table", 2);
    assert_eq!(count(&q, "birch_planks"), 0);
    assert_eq!(count(&q, "dark_oak_planks"), 0);
}

#[test]
fn interrupted_harvest_resets_and_full_pack_preserves_the_drop() {
    let (mut p, at) = beside_trunk(SEED, Some([-9528, 89, -15861]), 0., "birch");
    for _ in 0..90 {
        tick(&mut p, 1);
        let first = p.request_edit(0., PITCH, false, "8").unwrap();
        assert_eq!(p.commit_edit(&first), "working");
    }
    assert_eq!(p.input.percent(), 50);
    tick(&mut p, 2);
    assert_eq!(p.input.percent(), 0);
    assert!(p.sim.drops.is_empty());
    assert!(p.world.get(at).unwrap().is_some());

    let stack = serde_json::from_value(json!({"item":"craftverse:item:dirt","count":64})).unwrap();
    p.items.backpack = vec![Some(stack); p.rules.capacity];
    mine(&mut p, 0., at, 180);
    tick(&mut p, 30);
    assert_eq!(p.sim.drops[&p.instance].len(), 1);
    let mut q = reopen(&mut p);
    assert_eq!(q.world.get(at).unwrap(), None);
    assert_eq!(q.sim.drops[&q.instance][0].at, at.0);
    tick(&mut q, 1);
    assert_eq!(count(&q, "birch_log"), 0);
    assert!(q.inventory_action(r#"{"drop":["backpack",0]}"#));
    tick(&mut q, 60);
    assert_eq!(count(&q, "birch_log"), 1);
    assert!(q.sim.drops.is_empty());
}

#[test]
fn timber_placement_and_end_grain_follow_all_six_faces() {
    use craftverse_engine::registry::Facing::*;
    let mut p = Play::new(SEED, true);
    let mut tested = 0;
    let (_, layers) = p
        .bind_tile_models(&[materials::TileBinding::Block(
            "craftverse:block:oak_log".into(),
        )])
        .unwrap();
    for (i, (item, initial)) in p.materials.build.iter().enumerate() {
        let name = item.name();
        if !(name.ends_with("_log")
            || name.ends_with("_wood")
            || name.ends_with("_hyphae")
            || matches!(
                name.strip_prefix("stripped_").unwrap_or(name),
                "bamboo_block" | "warped_stem" | "crimson_stem"
            ))
        {
            continue;
        }
        tested += 1;
        let id = &p.materials.entries[*initial].state.id;
        assert_eq!(p.materials.initial[id], *initial);
        for (axis, faces, size, texture) in [
            ("x", [East, West], [3, 1, 1], [1, 2, 4096, 4096, 4096, 4096]),
            ("y", [Up, Down], [1, 3, 1], [0, 0, 1, 2, 0, 0]),
            ("z", [South, North], [1, 1, 3], [4096, 4096, 0, 0, 1, 2]),
        ] {
            for face in faces {
                let voxel = p.materials.placement(i, face);
                let index = voxel.id.index() as usize;
                let entry = &p.materials.entries[index];
                assert_eq!(entry.state.properties["axis"], axis, "{name}");
                assert_eq!(p.materials.part(id, size), index);
                if name == "oak_log" {
                    assert_eq!(layers[(entry.render() >> 24) as usize], texture);
                    assert_eq!(p.item_tiles()[i], 1);
                }
            }
        }
    }
    assert_eq!(tested, 50);
}

#[test]
fn exposed_stump_accepts_an_axe_after_the_workbench_is_removed() {
    let (mut p, at) = beside_trunk(785, None, 0., "spruce");
    mine(&mut p, 0., at, 180);
    let stump = p.pick(0., PITCH).unwrap().block;
    assert_eq!(stump, Block([-2023, 116, -1016]));
    assert_eq!(p.block_name(stump.0).unwrap().name(), "spruce_log");
    collect(&mut p, at, "spruce_log");
    make(&mut p, "craftverse:recipe:spruce_planks", 4);
    make(&mut p, "craftverse:recipe:crafting_table", 1);
    place(&mut p, 0., at, "crafting_table");
    mine(&mut p, 0., at, 225);
    tick(&mut p, 1);
    p.items.backpack[0] = serde_json::from_value(
        json!({"item":"craftverse:item:wooden_axe","count":1,"durability":59}),
    )
    .unwrap();
    let use_log = r#"{"verb":"use","yaw":0,"pitch":-0.48,"slot":0}"#;
    assert_eq!(p.command(p.epoch(), use_log), "ok");
    assert_eq!(p.block_name(stump.0).unwrap().name(), "stripped_spruce_log");
}
