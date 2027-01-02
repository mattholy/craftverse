//! Package activation, including the block mutations shared with scripts/package.py.
#[path = "fixtures/blocks.rs"]
mod blocks;
#[path = "fixtures/workshop.rs"]
mod workshop;
use workshop::{ADDON, PRESS, roots as select};

use blocks::{SALT, coast, roots};
use craftverse_content::official_package;
use craftverse_engine::{
    packs::{Active, LoadError, Package},
    registry::Source,
    workshop::{BlockUse, UseKind},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[test]
fn official_and_external_states_round_trip_through_the_same_world_palette() {
    blocks::replay(&mut String::new());
}

#[test]
fn placed_workstations_resolve_from_the_world_workshop() {
    let (book, _) = craftverse_content::default_workshop();
    for (name, kind, face_player) in [
        ("crafting_table", UseKind::Crafting, false),
        (
            "chest",
            UseKind::Storage {
                slots: 27,
                paired: true,
                requires_clear_top: true,
            },
            true,
        ),
        (
            "furnace",
            UseKind::Processing {
                station: "craftverse:station:furnace".to_string().try_into().unwrap(),
            },
            true,
        ),
    ] {
        let state = book
            .item(&format!("craftverse:item:{name}"))
            .unwrap()
            .places
            .as_ref()
            .unwrap();
        assert_eq!(
            book.block_use(&state.id),
            Some(&BlockUse { kind, face_player })
        );
        if face_player {
            assert_eq!(state.properties["facing"], "north");
        }
        if name == "furnace" {
            assert_eq!(state.properties["lit"], "false");
        }
    }
    let hopper = book
        .item("craftverse:item:hopper")
        .unwrap()
        .places
        .as_ref()
        .unwrap();
    assert!(book.block_use(&hopper.id).is_none());
}

#[test]
fn block_use_validation_rejects_bad_capacities_fields_and_undeclared_stations_atomically() {
    let mut active = Active::default();
    let base = official_package("base");
    let block = "coast:block:salt_brick";
    let id = block.to_owned().try_into().unwrap();
    let storage = |slots| json!({"block":block, "kind":"storage", "slots":slots});
    let process =
        json!({"block":block, "kind":"processing", "station":"craftverse:station:furnace"});
    let mut declared: Value = serde_json::from_str(coast(&[]).manifest).unwrap();
    declared["dependencies"] = json!({"craftverse":"*"});
    let declared = declared.to_string();
    let load = |active: &mut Active, uses: Value, depends: bool| {
        let data = json!({"format":1, "blockUses":uses}).to_string();
        let files = [
            SALT,
            Source {
                json: &data,
                ..PRESS
            },
        ];
        let mut pkg = coast(&files);
        if depends {
            pkg.manifest = &declared;
        }
        active.activate(&[base, pkg], &roots())
    };
    for slots in [1, 54] {
        load(&mut active, json!([storage(slots)]), false).unwrap();
        assert_eq!(
            active.workshop().block_use(&id).unwrap().kind,
            UseKind::Storage {
                slots,
                paired: false,
                requires_clear_top: false
            }
        );
    }
    load(&mut active, json!([process]), true).unwrap();
    let prior = active.lock().clone();
    let use_before = active.workshop().block_use(&id).unwrap().clone();
    assert_eq!(
        use_before.kind,
        UseKind::Processing {
            station: "craftverse:station:furnace".to_owned().try_into().unwrap()
        }
    );
    // Declaring a dependency grants station references, never ownership of its blocks.
    for uses in [
        json!([{"block":"craftverse:block:stone", "kind":"crafting"}]),
        json!([{"block":block, "kind":"processing", "station":"craftverse:station:furnace", "slots":1}]),
    ] {
        assert!(matches!(
            load(&mut active, uses, true),
            Err(LoadError::Workshop { .. })
        ));
        assert_eq!(active.lock(), &prior);
    }
    for uses in [
        json!([process]),
        json!([storage(0)]),
        json!([storage(55)]),
        json!([{"block":block,"kind":"storage","slots":27,"requiresClearTop":1}]),
        json!([{"block":block,"kind":"crafting","requiresClearTop":true}]),
        json!([storage(1), storage(2)]),
        json!([{"block":block, "kind":"storage"}]),
        json!([{"block":block, "kind":"processing"}]),
        json!([{"block":block, "kind":"processing","station":"coast:station:absent"}]),
        json!([{"block":block, "kind":"storage","slots":2,"station":"coast:station:press"}]),
        json!([{"block":block, "kind":"crafting", "slots":null}]),
        json!([{"block":block, "kind":"crafting", "facePlayer":true}]),
        json!([{"block":block, "kind":"crafting", "facePlayer":1}]),
        json!([{"block":block, "kind":"crafting", "grant":true}]),
        json!([{"block":block, "kind":"rotate"}]),
        json!([{"block":"coast:block:absent", "kind":"crafting"}]),
        json!([{"block":"coast:item:salt_brick", "kind":"crafting"}]),
    ] {
        assert!(
            matches!(
                load(&mut active, uses.clone(), false),
                Err(LoadError::Workshop { .. })
            ),
            "{uses}"
        );
        assert_eq!(active.lock(), &prior);
        assert_eq!(active.workshop().block_use(&id), Some(&use_before));
    }
}

#[test]
fn facing_must_resolve_in_each_finish_of_an_independent_block() {
    let mut active = Active::default();
    let data = json!({
        "format": 1,
        "blockUses": [{"block":"coast:block:salt_brick", "kind":"crafting", "facePlayer":true}]
    })
    .to_string();
    let load = |active: &mut Active, block: &Value| {
        let json = block.to_string();
        let files = [
            Source {
                json: &json,
                ..SALT
            },
            Source {
                json: &data,
                ..PRESS
            },
        ];
        active.activate(&[coast(&files)], &select("coast"))
    };
    let mut block: Value = serde_json::from_str(SALT.json).unwrap();
    let state =
        |finish, facing| json!({"properties":{"finish":finish,"facing":facing},"brightness":0});
    block["definition"]["states"] =
        json!(["north", "east", "south", "west"].map(|f| state("raw", f)));
    load(&mut active, &block).unwrap();
    block["definition"]["states"]
        .as_array_mut()
        .unwrap()
        .push(state("polished", "north"));
    assert!(matches!(
        load(&mut active, &block),
        Err(LoadError::Workshop { .. })
    ));
    block.as_object_mut().unwrap().remove("definition");
    assert!(matches!(
        load(&mut active, &block),
        Err(LoadError::Workshop { .. })
    ));
}

#[test]
fn wood_variants_drop_themselves_and_craft_matching_placeable_planks() {
    let (book, _) = craftverse_content::default_workshop();
    let furnace = "craftverse:station:furnace";
    let processor = book.processor(furnace).unwrap();
    let check_block = |name: &str, ticks: u16, fuel| {
        let id = format!("craftverse:item:{name}");
        let block = book.item(&id).unwrap().places.as_ref().unwrap();
        assert_eq!(block.id.as_str(), format!("craftverse:block:{name}"));
        let item = workshop::stack(&id, 1);
        let mut axe = workshop::stack("craftverse:item:wooden_axe", 1);
        axe.as_mut().unwrap().durability = Some(59);
        let faster = book.harvest(block, &axe, false).unwrap();
        assert_eq!(
            (faster.ticks, faster.wear),
            (ticks.div_ceil(6) * 3, 1),
            "{name}"
        );
        for natural in [true, false] {
            let rule = book.harvest(block, &None, natural).unwrap();
            assert!(rule.world_drop, "{name}");
            assert_eq!((rule.ticks, rule.wear), (ticks, 0), "{name}");
            assert!(
                rule.drops([0, 0, 0], || unreachable!())
                    .eq(item.iter().cloned()),
                "{name}"
            );
        }
        let mut machine = book.station(furnace).unwrap().create();
        machine.slots[1] = item;
        assert_eq!(processor.valid(&machine), fuel, "{name}");
    };
    check_block("crafting_table", 225, true);
    assert!(book.item("craftverse:item:plank").is_none());
    for wood in [
        "acacia", "bamboo", "birch", "cherry", "crimson", "dark_oak", "jungle", "mangrove", "oak",
        "pale_oak", "poplar", "spruce", "warped",
    ] {
        let (parts, yield_count, fuel): (&[&str], _, _) = match wood {
            "crimson" | "warped" => (&["stem", "hyphae"], 4, false),
            "bamboo" => (&["block"], 2, true),
            _ => (&["log", "wood"], 4, true),
        };
        check_block(&format!("{wood}_planks"), 180, fuel);
        check_block(&format!("{wood}_fence"), 180, fuel);
        check_block(&format!("{wood}_fence_gate"), 180, fuel);
        check_block(&format!("{wood}_door"), 270, fuel);
        let planks = format!("craftverse:item:{wood}_planks");
        for part in parts {
            for prefix in ["", "stripped_"] {
                let name = format!("{prefix}{wood}_{part}");
                check_block(&name, 180, fuel);
                let input = format!("craftverse:item:{name}");
                let mut axe = workshop::stack("craftverse:item:wooden_axe", 1);
                axe.as_mut().unwrap().durability = Some(59);
                for axis in ["x", "y", "z"] {
                    let mut state = book.item(&input).unwrap().places.clone().unwrap();
                    state.properties.insert("axis".into(), axis.into());
                    assert!(book.transform(&state, &None).is_none());
                    if prefix.is_empty() {
                        let (result, wear) = book.transform(&state, &axe).unwrap();
                        assert_eq!(result.id.name(), format!("stripped_{name}"));
                        assert_eq!(result.properties, state.properties);
                        assert_eq!(wear, 1);
                    } else {
                        assert!(book.transform(&state, &axe).is_none());
                    }
                }
                for slot in 0..4 {
                    let mut grid = [None, None, None, None];
                    let mut bag = [None];
                    let expected = workshop::stack(&planks, yield_count);
                    grid[slot] = workshop::stack(&input, 2);
                    assert_eq!(book.preview(&grid), expected.as_ref(), "{name}");
                    assert!(book.craft(&mut grid, &mut bag), "{name}");
                    assert_eq!(bag, [expected]);
                    assert_eq!(grid[slot], workshop::stack(&input, 1));
                }
            }
        }
        let mut grid = std::array::from_fn(|_| workshop::stack(&planks, 1));
        let mut bag = [None];
        assert!(book.craft(&mut grid, &mut bag), "{wood}");
        assert_eq!(bag, [workshop::stack("craftverse:item:crafting_table", 1)]);
    }
}

#[test]
fn two_vertical_planks_make_four_sticks_in_either_column() {
    let (book, _) = craftverse_content::default_workshop();
    let stick = book.item("craftverse:item:stick").unwrap();
    assert!(stick.places.is_none());
    assert_eq!(stick.limit.get(), 64);
    let a = workshop::stack("craftverse:item:oak_planks", 1);
    let b = workshop::stack("craftverse:item:warped_planks", 1);
    let sticks = workshop::stack(stick.id.as_str(), 4);
    for column in 0..2 {
        let mut grid = [None, None, None, None];
        grid[column] = a.clone();
        grid[column + 2] = b.clone();
        let mut bag = [None];
        assert_eq!(book.preview(&grid), sticks.as_ref());
        assert!(book.craft(&mut grid, &mut bag));
        assert_eq!(bag[0], sticks);
        assert!(grid.iter().all(Option::is_none));
    }
    for grid in [
        [a.clone(), b.clone(), None, None],
        [a, None, None, b],
        [
            workshop::stack("craftverse:item:oak_planks", 2),
            None,
            None,
            None,
        ],
    ] {
        assert!(book.preview(&grid).is_none());
    }
}

#[test]
fn wooden_pick_needs_the_top_row_and_two_centered_sticks() {
    let (book, _) = craftverse_content::default_workshop();
    let block = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&block).unwrap();
    let item = |name| workshop::stack(&format!("craftverse:item:{name}"), 1);
    let mut grid = [
        item("spruce_planks"),
        item("bamboo_planks"),
        item("warped_planks"),
        None,
        item("stick"),
        None,
        None,
        item("stick"),
        None,
    ];
    let recipe = "craftverse:recipe:wooden_pickaxe"
        .to_owned()
        .try_into()
        .unwrap();
    let mut bag = grid.clone();
    assert!(
        book.place_recipe(&recipe, &mut [None, None, None, None], &mut bag)
            .is_none()
    );
    assert_eq!(bag, grid);
    for (i, wrong) in [
        (1, item("oak_log")),
        (4, None),
        (6, item("stick")),
        (7, None),
    ] {
        let mut bad = grid.clone();
        bad[i] = wrong;
        assert!(table.preview(&bad).is_none());
        assert!(!table.craft(&mut bad, &mut [None]));
    }
    let mut shifted = grid.clone();
    shifted.swap(4, 3);
    shifted.swap(7, 6);
    assert!(table.preview(&shifted).is_none());
    let mut slots = std::array::from_fn(|_| None);
    table.place_recipe(&recipe, &mut slots, &mut bag).unwrap();
    // The three different planks are interchangeable across the top row.
    for plank in &grid[..3] {
        assert!(slots[..3].contains(plank));
    }
    assert_eq!(slots[3..], grid[3..]);
    assert!(bag.iter().all(Option::is_none));
    assert!(table.craft(&mut grid, &mut bag));
    let result = bag[0].as_ref().unwrap();
    assert_eq!(result.item.as_str(), "craftverse:item:wooden_pickaxe");
    assert_eq!((result.count.get(), result.durability), (1, Some(59)));
    assert!(grid.iter().all(Option::is_none));
    assert!(bag[1..].iter().all(Option::is_none));
}

#[test]
fn crafted_picks_separate_speed_from_harvest_level() {
    let (book, _) = craftverse_content::default_workshop();
    let block = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&block).unwrap();
    let item = |name| workshop::stack(&format!("craftverse:item:{name}"), 1);
    for (head, pick, durability, ore, ticks, drop) in [
        (
            "copper_ingot",
            "copper_pickaxe",
            190,
            "deepslate_copper_ore",
            81,
            Some(("raw_copper", 2..=5)),
        ),
        (
            "iron_ingot",
            "iron_pickaxe",
            250,
            "diamond_ore",
            45,
            Some(("diamond", 1..=1)),
        ),
        ("gold_ingot", "golden_pickaxe", 32, "diamond_ore", 75, None),
        (
            "diamond",
            "diamond_pickaxe",
            1561,
            "obsidian",
            564,
            Some(("obsidian", 1..=1)),
        ),
    ] {
        let mut grid = [
            item(head),
            item(head),
            item(head),
            None,
            item("stick"),
            None,
            None,
            item("stick"),
            None,
        ];
        let mut bag = [None];
        assert!(table.craft(&mut grid, &mut bag), "{pick}");
        let tool = bag[0].as_ref().unwrap();
        assert_eq!(
            (tool.item.name(), tool.durability),
            (pick, Some(durability))
        );
        let state = book
            .item(&format!("craftverse:item:{ore}"))
            .unwrap()
            .places
            .as_ref()
            .unwrap();
        let rule = book.harvest(state, &bag[0], true).unwrap();
        assert_eq!(
            (rule.ticks, rule.wear, rule.qualified()),
            (ticks, 1, drop.is_some()),
            "{pick}"
        );
        for x in 0..32 {
            let mut drops = rule.drops([x, 0, 0], || unreachable!());
            if let Some((name, amounts)) = &drop {
                let stack = drops.next().unwrap();
                assert_eq!(stack.item.name(), *name);
                assert!(amounts.contains(&stack.count.get()));
            }
            assert!(drops.next().is_none());
        }
    }
}

#[test]
fn surface_materials_require_the_right_sand_color_and_gravel_roll() {
    let (book, _) = craftverse_content::default_workshop();
    let item = |name: &str, n| workshop::stack(&format!("craftverse:item:{name}"), n);
    for color in ["", "red_"] {
        let sand = format!("{color}sand");
        let stone = format!("{sand}stone");
        let slab = format!("{stone}_slab");
        for (slots, output, n) in [
            ([sand.as_str(); 4], stone.clone(), 1),
            ([stone.as_str(); 4], format!("cut_{stone}"), 4),
            ([&slab, "", &slab, ""], format!("chiseled_{stone}"), 1),
        ] {
            let mut grid = slots.map(|name| if name.is_empty() { None } else { item(name, 1) });
            let mut bag = [None];
            assert!(book.craft(&mut grid, &mut bag), "{output}");
            assert_eq!(bag[0], item(&output, n));
            assert!(grid.iter().all(Option::is_none));
        }
    }
    let grid = |a, b| [a, b, b, a].map(|name| item(name, 1));
    assert!(book.preview(&grid("sand", "red_sand")).is_none());
    for (a, b) in [("dirt", "gravel"), ("gravel", "dirt")] {
        assert_eq!(book.preview(&grid(a, b)), item("coarse_dirt", 4).as_ref());
    }
    let gravel = book
        .item("craftverse:item:gravel")
        .unwrap()
        .places
        .as_ref()
        .unwrap();
    for natural in [true, false] {
        let rule = book.harvest(gravel, &None, natural).unwrap();
        for roll in 0..100 {
            let name = if roll < 10 { "flint" } else { "gravel" };
            assert!(rule.drops([0; 3], || roll).eq(item(name, 1)));
        }
    }
}

#[test]
fn harvesting_stone_variants_separates_break_time_wear_and_loot() {
    let (book, _) = craftverse_content::default_workshop();
    let tool = |id| {
        let mut slot = workshop::stack(id, 1);
        slot.as_mut().unwrap().durability = book.item(id).unwrap().durability.map(|n| n.get());
        slot
    };
    let wooden = tool("craftverse:item:wooden_pickaxe");
    let pick = tool("craftverse:item:pick");
    let shovel = tool("craftverse:item:spade");
    for (block, drop, hand_steps, wood_steps, pick_steps) in [
        ("stone", "cobblestone", 450, 69, 36),
        ("sandstone", "sandstone", 240, 36, 18),
        ("red_sandstone", "red_sandstone", 240, 36, 18),
        ("cut_sandstone", "cut_sandstone", 240, 36, 18),
        ("cut_red_sandstone", "cut_red_sandstone", 240, 36, 18),
        ("chiseled_sandstone", "chiseled_sandstone", 240, 36, 18),
        (
            "chiseled_red_sandstone",
            "chiseled_red_sandstone",
            240,
            36,
            18,
        ),
        ("smooth_sandstone", "smooth_sandstone", 600, 90, 45),
        ("smooth_red_sandstone", "smooth_red_sandstone", 600, 90, 45),
        ("cobblestone", "cobblestone", 600, 90, 45),
        ("blackstone", "blackstone", 450, 69, 36),
        ("deepslate", "cobbled_deepslate", 900, 135, 69),
        ("cobbled_deepslate", "cobbled_deepslate", 1050, 159, 81),
        ("furnace", "furnace", 1050, 159, 81),
        ("netherrack", "netherrack", 120, 18, 9),
        ("bricks", "bricks", 600, 90, 45),
        ("brick_wall", "brick_wall", 600, 90, 45),
        ("terracotta", "terracotta", 375, 57, 30),
        ("red_terracotta", "red_terracotta", 375, 57, 30),
        (
            "red_glazed_terracotta",
            "red_glazed_terracotta",
            420,
            63,
            33,
        ),
        ("nether_bricks", "nether_bricks", 600, 90, 45),
        ("nether_brick_fence", "nether_brick_fence", 600, 90, 45),
    ] {
        let state = book
            .item(&format!("craftverse:item:{block}"))
            .unwrap()
            .places
            .as_ref()
            .unwrap();
        let expected = workshop::stack(&format!("craftverse:item:{drop}"), 1);
        for natural in [false, true] {
            for (held, ticks) in [(&wooden, wood_steps), (&pick, pick_steps)] {
                let rule = book.harvest(state, held, natural).unwrap();
                assert!(rule.world_drop && rule.qualified(), "{block}");
                assert_eq!((rule.ticks, rule.wear), (ticks, 1), "{block}");
                assert!(
                    rule.drops([1, 2, 3], || unreachable!())
                        .eq(expected.iter().cloned()),
                    "{block}"
                );
            }
            for (held, wear) in [(&None, 0), (&shovel, 1)] {
                let rule = book.harvest(state, held, natural).unwrap();
                assert_eq!((rule.ticks, rule.wear), (hand_steps, wear), "{block}");
                assert!(!rule.qualified());
                assert!(rule.drops([1, 2, 3], || unreachable!()).next().is_none());
            }
        }
    }
}

#[test]
fn furnace_fuels_burn_for_their_own_duration_and_only_for_an_eligible_input() {
    let (book, _) = craftverse_content::default_workshop();
    let furnace = "craftverse:station:furnace";
    let processor = book.processor(furnace).unwrap();
    for (fuel, ticks) in [
        ("bamboo", 150),
        ("white_carpet", 201),
        ("stick", 300),
        ("oak_slab", 450),
        ("oak_hanging_sign", 2400),
        ("dried_kelp_block", 12003),
        ("wooden_pickaxe", 600),
        ("wooden_axe", 600),
        ("chest", 900),
        ("oak_planks", 900),
        ("coal_block", 48000),
        ("charcoal", 4800),
        ("coal", 4800),
    ] {
        let mut machine = book.station(furnace).unwrap().create();
        let id = format!("craftverse:item:{fuel}");
        let mut stack = workshop::stack(&id, 1);
        stack.as_mut().unwrap().durability = book.item(&id).unwrap().durability.map(|_| 1);
        machine.slots[0] = workshop::stack("craftverse:item:dirt", 1);
        machine.slots[1] = stack.clone();
        assert!(!processor.step(&mut machine), "{fuel}");
        assert_eq!(machine.slots[1], stack);
        machine.slots[0] = workshop::stack("craftverse:item:cobblestone", 1);
        assert!(processor.step(&mut machine), "{fuel}");
        assert_eq!((machine.duration, machine.remaining), (ticks, ticks - 1));
        assert!(machine.slots[1].is_none());
    }
}

#[test]
fn furnace_recipes_commit_once_on_the_six_hundredth_step() {
    let (book, _) = craftverse_content::default_workshop();
    let furnace = "craftverse:station:furnace";
    let processor = book.processor(furnace).unwrap();
    for (input, result, xp) in [
        ("cobblestone", "stone", 10u32),
        ("stone", "smooth_stone", 10),
        ("cobbled_deepslate", "deepslate", 10),
        ("sand", "glass", 10),
        ("sandstone", "smooth_sandstone", 10),
        ("red_sandstone", "smooth_red_sandstone", 10),
        ("netherrack", "nether_brick", 10),
        ("oak_log", "charcoal", 15),
        ("stripped_spruce_wood", "charcoal", 15),
        ("coal_ore", "coal", 10),
        ("deepslate_coal_ore", "coal", 10),
        ("raw_iron", "iron_ingot", 70),
        ("raw_copper", "copper_ingot", 70),
        ("raw_gold", "gold_ingot", 100),
        ("deepslate_lapis_ore", "lapis_lazuli", 20),
        ("nether_gold_ore", "gold_ingot", 100),
        ("ancient_debris", "netherite_scrap", 200),
        ("iron_ore", "iron_ingot", 70),
        ("deepslate_iron_ore", "iron_ingot", 70),
        ("copper_ore", "copper_ingot", 70),
        ("deepslate_copper_ore", "copper_ingot", 70),
        ("red_sand", "glass", 10),
        ("oak_leaves", "leaf_litter", 10),
        ("stone_bricks", "cracked_stone_bricks", 10),
        ("blue_terracotta", "blue_glazed_terracotta", 10),
        ("clay", "terracotta", 35),
        ("clay_ball", "brick", 30),
        ("wet_sponge", "sponge", 15),
    ] {
        let mut machine = book.station(furnace).unwrap().create();
        machine.slots[0] = workshop::stack(&format!("craftverse:item:{input}"), 1);
        machine.slots[1] = workshop::stack("craftverse:item:stick", 2);
        for _ in 1..600 {
            assert!(processor.step(&mut machine), "{input}");
        }
        assert!(machine.output.is_none() && machine.slots[0].is_some());
        assert!(machine.recipes_used.is_empty());
        assert!(processor.step(&mut machine));
        assert_eq!(
            machine.output,
            workshop::stack(&format!("craftverse:item:{result}"), 1)
        );
        assert_eq!(machine.slots, [None, None]);
        let fraction = (xp % 100) as u8;
        assert_eq!(
            processor.take_experience(&mut machine.clone(), || fraction),
            xp / 100
        );
        assert_eq!(
            processor.take_experience(&mut machine, || fraction.saturating_sub(1)),
            xp.div_ceil(100)
        );
        assert!(machine.recipes_used.is_empty());
        assert!(!processor.step(&mut machine));
    }
}

#[test]
fn chest_and_furnace_require_eight_matching_materials_around_an_empty_center() {
    let (book, _) = craftverse_content::default_workshop();
    let block = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&block).unwrap();
    let stone = workshop::stack("craftverse:item:stone", 1);
    let old_cost = [
        workshop::stack("craftverse:item:stone", 4),
        workshop::stack("craftverse:item:bricks", 1),
        None,
        None,
    ];
    assert!(book.preview(&old_cost).is_none());
    for (name, materials) in [
        (
            "chest",
            ["spruce_planks", "bamboo_planks", "crimson_planks"],
        ),
        (
            "furnace",
            ["cobblestone", "blackstone", "cobbled_deepslate"],
        ),
    ] {
        let recipe = format!("craftverse:recipe:{name}").try_into().unwrap();
        let expected = workshop::stack(&format!("craftverse:item:{name}"), 1);
        let mut bag = std::array::from_fn::<_, 8, _>(|i| {
            workshop::stack(&format!("craftverse:item:{}", materials[i % 3]), 1)
        });
        let before = bag.clone();
        assert!(
            book.place_recipe(&recipe, &mut Default::default(), &mut bag)
                .is_none()
        );
        assert_eq!(bag, before);
        let mut grid = Default::default();
        table.place_recipe(&recipe, &mut grid, &mut bag).unwrap();
        assert!(bag.iter().all(Option::is_none));
        assert!(grid[4].is_none());
        assert_eq!(grid.iter().flatten().count(), 8);
        assert_eq!(table.preview(&grid), expected.as_ref());
        for (index, cell) in [(4, grid[0].clone()), (8, None), (8, stone.clone())] {
            let mut invalid = grid.clone();
            invalid[index] = cell;
            let prior = invalid.clone();
            assert!(table.preview(&invalid).is_none());
            assert!(!table.craft(&mut invalid, &mut bag));
            assert_eq!(invalid, prior);
            assert!(bag.iter().all(Option::is_none));
        }
        assert!(table.craft(&mut grid, &mut bag));
        assert_eq!(bag[0], expected);
        assert!(bag[1..].iter().all(Option::is_none));
        assert!(grid.iter().all(Option::is_none));
    }
}

#[test]
fn crafting_table_accepts_mixed_planks_and_requires_four_occupied_slots() {
    let (book, _) = craftverse_content::default_workshop();
    let table = "craftverse:recipe:crafting_table"
        .to_string()
        .try_into()
        .unwrap();
    let mut bag = ["oak", "bamboo", "warped", "crimson"]
        .map(|wood| workshop::stack(&format!("craftverse:item:{wood}_planks"), 1));
    let mut grid = Default::default();
    book.place_recipe(&table, &mut grid, &mut bag).unwrap();
    assert!(bag.iter().all(Option::is_none));
    let mut full = [workshop::stack("craftverse:item:stone", 64)];
    let before = grid.clone();
    assert!(!book.craft(&mut grid, &mut full));
    assert_eq!(grid, before);
    assert!(book.craft(&mut grid, &mut bag));
    assert_eq!(bag[0], workshop::stack("craftverse:item:crafting_table", 1));
    assert!(grid.iter().all(Option::is_none));

    let board = workshop::stack("craftverse:item:oak_planks", 1);
    for mut invalid in [
        [
            workshop::stack("craftverse:item:oak_planks", 4),
            None,
            None,
            None,
        ],
        [board.clone(), board.clone(), board.clone(), None],
        [
            board.clone(),
            board.clone(),
            board,
            workshop::stack("craftverse:item:oak_log", 1),
        ],
    ] {
        let prior = invalid.clone();
        assert!(!book.craft(&mut invalid, &mut bag));
        assert_eq!(invalid, prior);
    }
}

#[test]
fn sdk_cases_and_failed_replacements_leave_the_entire_previous_selection_intact() {
    let cases: Vec<(String, String, Value)> =
        serde_json::from_str(include_str!("../../../tests/fixtures/block-cases.json")).unwrap();
    let base = official_package("fixture-base");
    let mut active = Active::default();
    active
        .activate(
            &[base],
            &BTreeMap::from([("craftverse".into(), "*".into())]),
        )
        .unwrap();
    let prior = active.lock().clone();
    let catalog = active.catalog().manifest();
    for (expectation, path, replacement) in cases {
        let mut data: Value = serde_json::from_str(SALT.json).unwrap();
        *data.pointer_mut(&path).unwrap() = replacement;
        let files = [Source {
            json: &data.to_string(),
            ..SALT
        }];
        let mut candidate = Active::default();
        let target = if expectation == "valid" {
            &mut candidate
        } else {
            &mut active
        };
        let result = target.activate(&[base, coast(&files)], &roots());
        assert_eq!(
            result.is_ok(),
            expectation == "valid",
            "{path}: {data}: {result:?}"
        );
        assert_eq!(active.lock(), &prior);
        assert_eq!(active.catalog().manifest(), catalog);
        assert!(active.registry().block("coast:block:salt_brick").is_none());
    }
    assert!(
        active
            .activate(&[base, coast(&[SALT, SALT])], &roots())
            .is_err()
    );
    let mut files = base.files.to_vec();
    let lamp = files
        .iter_mut()
        .find(|s| s.path == "data/blocks/glowstone.json")
        .unwrap();
    let mut data: Value = serde_json::from_str(lamp.json).unwrap();
    data["definition"]["states"][0]["brightness"] = Value::from(16);
    let bad = data.to_string();
    lamp.json = &bad;
    let broken = Package {
        files: &files,
        ..base
    };
    assert!(
        active
            .activate(&[broken, coast(&[SALT])], &roots())
            .is_err()
    );
    assert_eq!(active.lock(), &prior);
    assert_eq!(active.catalog().manifest(), catalog);
    assert!(active.registry().block("coast:block:salt_brick").is_none());
}

#[test]
fn shared_and_independent_workshops() {
    workshop::replay(&mut String::new());
}

#[test]
fn staged_errors_do_not_change_live_catalog() {
    let base = official_package("base");
    let mut active = Active::default();
    active.activate(&[base], &select("craftverse")).unwrap();
    let before = active.lock().clone();
    let mut bad = vec![
        ("/items/0/limit", json!(0)),
        ("/items/0/id", json!("other:item:salt")),
        ("/items/1/places/id", json!("coast:item:salt_brick")),
        ("/recipes/0/output/item", json!("coast:block:salt_brick")),
        ("/recipes/0/id", json!("coast:process:pack")),
        ("/processes/0/id", json!("coast:recipe:press_salt")),
        ("/starts/0/id", json!("coast:world:starter")),
        ("/items/1/places/properties/facing", json!("north")),
        ("/items/1/places/id", json!("coast:block:absent")),
        ("/tags/0/items/0", json!("coast:item:absent")),
        ("/recipes/0/pattern/any/0/tag", json!("coast:tag:absent")),
        ("/recipes/0/pattern/any/0/count", json!(9)),
        ("/recipes/0/pattern/any", json!([])),
        ("/recipes/0/output/count", json!(5)),
        ("/recipes/0/remainder/count", json!(3)),
        (
            "/recipes/0/output",
            json!({"item":"coast:item:salt_brick","count":1,"durability":1}),
        ),
        ("/stations/0/slots", json!([1])),
        ("/processes/0/ticks", json!(0)),
        ("/processes/0/station", json!("coast:station:absent")),
        ("/processes/0/output/count", json!(3)),
        ("/starts/0/items/0/item", json!("craftverse:item:stone")),
        ("/starts/0/items/0/count", json!(9)),
        ("/starts/0/capacity", json!(257)),
    ];
    let valid: Value = serde_json::from_str(PRESS.json).unwrap();
    for section in [
        "items",
        "stations",
        "processes",
        "recipes",
        "starts",
        "tags",
    ] {
        let mut list = valid[section].clone();
        list.as_array_mut().unwrap().push(valid[section][0].clone());
        let mut copy = valid.clone();
        copy[section] = list;
        bad.push(("", copy));
    }
    for (section, kind) in [("recipes", "recipe"), ("processes", "process")] {
        let mut conflicting = valid[section][0].clone();
        conflicting["id"] = json!(format!("coast:{kind}:alternative"));
        if section == "recipes" {
            conflicting["pattern"] =
                json!({"fixed":[null,null,{"item":"coast:item:salt","count":1},null]});
        }
        let mut copy = valid.clone();
        copy[section].as_array_mut().unwrap().push(conflicting);
        bad.push(("", copy));
    }
    for (path, replacement) in bad {
        let mut data = valid.clone();
        *data.pointer_mut(path).unwrap_or_else(|| panic!("{path}")) = replacement;
        let files = [
            SALT,
            Source {
                json: &data.to_string(),
                ..PRESS
            },
        ];
        let result = active.activate(&[base, coast(&files)], &blocks::roots());
        assert!(
            matches!(result, Err(LoadError::Workshop { .. })),
            "{path}: {data} {result:?}"
        );
        assert_eq!(active.lock(), &before);
        assert!(active.workshop().item("coast:item:salt").is_none());
        assert!(
            active
                .workshop()
                .start("craftverse:start:starter")
                .is_some()
        );
    }
    assert!(
        active
            .activate(&[ADDON, coast(&[SALT, PRESS])], &select("shore"))
            .is_err()
    );
    let source = base.files.iter().find(|f| f.path == PRESS.path).unwrap();
    let limit = active
        .workshop()
        .item("craftverse:item:pick")
        .unwrap()
        .durability
        .unwrap()
        .get();
    for durability in [0, limit + 1] {
        let mut data: Value = serde_json::from_str(source.json).unwrap();
        data["starts"][0]["items"][4]["durability"] = json!(durability);
        let mut files = base.files.to_vec();
        let json = data.to_string();
        files
            .iter_mut()
            .find(|s| s.path == PRESS.path)
            .unwrap()
            .json = &json;
        assert!(
            active
                .activate(
                    &[Package {
                        files: &files,
                        ..base
                    }],
                    &select("craftverse")
                )
                .is_err()
        );
    }
    assert_eq!(active.lock(), &before);
}

#[test]
fn definitions_cannot_claim_another_kind_even_if_unreferenced() {
    let mut active = Active::default();
    let data = json!({
        "format": 1,
        "items": [{"id":"coast:item:salt","limit":8},{"id":"coast:item:other","limit":8}],
        "tags": [{"id":"coast:tag:salt","items":["coast:item:salt"]}],
        "attributes": [{"id":"coast:attribute:salt","initial":1,"max":3},{"id":"coast:attribute:other","initial":1,"max":3}],
        "effects": [{"id":"coast:effect:salt","attribute":"coast:attribute:salt","bonus":1,"ticks":3,"layers":1}],
        "gathering": {
            "toolKinds": ["coast:tool_kind:salt"],
            "tables": [{"id":"coast:loot_table:salt","drops":[{"stack":{"item":"coast:item:salt","count":1}}]}]
        },
        "stations": [{"id":"coast:station:salt","slots":[4],"output":4}]
    });
    let mut load = |value: &Value| {
        let json = value.to_string();
        let files = [Source {
            json: &json,
            ..PRESS
        }];
        active.activate(&[coast(&files)], &select("coast"))
    };
    load(&data).unwrap();
    for path in [
        "/items/1/id",
        "/tags/0/id",
        "/attributes/1/id",
        "/effects/0/id",
        "/gathering/toolKinds/0",
        "/gathering/tables/0/id",
        "/stations/0/id",
    ] {
        let mut wrong = data.clone();
        *wrong.pointer_mut(path).unwrap() = json!("coast:block:salt");
        assert!(
            matches!(load(&wrong), Err(LoadError::Workshop { .. })),
            "{path}"
        );
    }
}

#[test]
fn wooden_axe_accepts_mixed_planks_in_either_mirror_and_column() {
    let (book, _) = craftverse_content::default_workshop();
    let table_id = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&table_id).unwrap();
    for left in 0..=1 {
        for mirror in [false, true] {
            let mut grid = std::array::from_fn(|_| None);
            let cell = |x: usize, y: usize| left + if mirror { 1 - x } else { x } + y * 3;
            for (x, y, item) in [
                (0, 0, "oak_planks"),
                (1, 0, "bamboo_planks"),
                (0, 1, "warped_planks"),
                (1, 1, "stick"),
                (1, 2, "stick"),
            ] {
                grid[cell(x, y)] = workshop::stack(&format!("craftverse:item:{item}"), 1);
            }
            let mut wrong = grid.clone();
            wrong.swap(cell(1, 2), cell(0, 2));
            assert!(table.preview(&wrong).is_none());
            let mut bag = [None];
            assert!(table.craft(&mut grid, &mut bag));
            let axe = bag[0].as_ref().unwrap();
            assert_eq!(axe.item.as_str(), "craftverse:item:wooden_axe");
            assert_eq!(axe.durability, Some(59));
            assert!(grid.iter().all(Option::is_none));
        }
    }
}

fn building_material(book: &craftverse_engine::workshop::Workshop, name: &str) -> String {
    match name {
        "quartz" | "purpur" => format!("{name}_block"),
        n if n.ends_with("brick") || n == "deepslate_tile" => format!("{n}s"),
        n if book.item(&format!("craftverse:item:{n}_planks")).is_some() => {
            format!("{n}_planks")
        }
        n => n.to_owned(),
    }
}

#[test]
fn slab_recipes_use_one_full_row_and_yield_six() {
    let (book, _) = craftverse_content::default_workshop();
    let block = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&block).unwrap();
    let item = |name: &str| workshop::stack(&format!("craftverse:item:{name}"), 1);
    let empty = std::array::from_fn(|_| None);
    let recipes = serde_json::to_value(table.recipe_book(&empty, &[])).unwrap();
    let slabs = recipes
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| {
            r["output"]["item"]
                .as_str()?
                .strip_prefix("craftverse:item:")?
                .strip_suffix("_slab")
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(slabs.len(), 105);
    assert!(!slabs.contains("petrified_oak"));
    for name in slabs {
        let source = building_material(&book, name);
        let output = workshop::stack(&format!("craftverse:item:{name}_slab"), 6);
        for row in 0..3 {
            let mut grid = empty.clone();
            grid[row * 3..row * 3 + 3].fill(item(&source));
            assert_eq!(table.preview(&grid), output.as_ref(), "{name} row {row}");
            let mut bag = [None];
            assert!(table.craft(&mut grid, &mut bag));
            assert_eq!(bag[0], output);
            assert_eq!(grid, empty);
        }
    }
    for (a, b, c, output) in [
        (
            "quartz_block",
            "quartz_pillar",
            "chiseled_quartz_block",
            "quartz",
        ),
        ("purpur_block", "purpur_pillar", "purpur_block", "purpur"),
        ("sandstone", "chiseled_sandstone", "sandstone", "sandstone"),
        (
            "red_sandstone",
            "chiseled_red_sandstone",
            "red_sandstone",
            "red_sandstone",
        ),
    ] {
        let mut grid = empty.clone();
        grid[..3].clone_from_slice(&[item(a), item(b), item(c)]);
        assert_eq!(
            table.preview(&grid).unwrap().item.name(),
            format!("{output}_slab")
        );
    }
    let mut grid = empty;
    grid[..3].fill(item("oak_planks"));
    grid[1] = item("spruce_planks");
    assert!(table.preview(&grid).is_none());
    grid.swap(1, 3);
    assert!(table.preview(&grid).is_none());
}

#[test]
fn double_slab_loot_requires_a_suitable_tool_and_costs_one_use() {
    let (book, _) = craftverse_content::default_workshop();
    for (name, kind, ticks, qualified) in [
        ("oak", None, 180, true),
        ("oak", Some("wooden_axe"), 90, true),
        ("red_wool", None, 72, true),
        ("stone", None, 600, false),
        ("sandstone", Some("wooden_pickaxe"), 90, true),
        ("mud_brick", Some("wooden_pickaxe"), 69, true),
        ("petrified_oak", Some("wooden_axe"), 600, false),
        ("petrified_oak", Some("wooden_pickaxe"), 90, true),
        ("snow_brick", Some("wooden_pickaxe"), 60, false),
        ("snow_brick", Some("spade"), 9, true),
        ("cut_copper", Some("wooden_pickaxe"), 450, false),
        ("cut_copper", Some("pick"), 69, true),
    ] {
        let item = format!("craftverse:item:{name}_slab");
        let mut state = book.item(&item).unwrap().places.clone().unwrap();
        let held = kind.and_then(|k| workshop::stack(&format!("craftverse:item:{k}"), 1));
        for (layer, n) in [("bottom", 1), ("top", 1), ("double", 2)] {
            state.properties.insert("type".into(), layer.into());
            let rule = book.harvest(&state, &held, false).unwrap();
            assert_eq!(
                (rule.ticks, rule.qualified(), rule.wear),
                (ticks, qualified, u16::from(kind.is_some())),
                "{name}"
            );
            let expected = if qualified {
                workshop::stack(&item, n)
            } else {
                None
            };
            assert!(
                rule.drops([0; 3], || unreachable!()).eq(expected),
                "{name} {layer}"
            );
        }
    }
}

#[test]
fn stairs_require_six_materials_in_either_mirror_and_yield_four() {
    let (book, _) = craftverse_content::default_workshop();
    let block = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&block).unwrap();
    let item = |name: &str| workshop::stack(&format!("craftverse:item:{name}"), 1);
    let empty = std::array::from_fn(|_| None);
    let recipes = serde_json::to_value(table.recipe_book(&empty, &[])).unwrap();
    let stairs = recipes
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| {
            r["output"]["item"]
                .as_str()?
                .strip_prefix("craftverse:item:")?
                .strip_suffix("_stairs")
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(stairs.len(), 102);
    for name in stairs {
        let source = building_material(&book, name);
        let output = workshop::stack(&format!("craftverse:item:{name}_stairs"), 4);
        for slots in [[0, 3, 4, 6, 7, 8], [2, 4, 5, 6, 7, 8]] {
            let mut grid = empty.clone();
            for i in slots {
                grid[i] = item(&source);
            }
            assert_eq!(table.preview(&grid), output.as_ref(), "{name}");
            let mut bag = [None];
            assert!(table.craft(&mut grid, &mut bag));
            assert_eq!(bag[0], output);
            assert_eq!(grid, empty);
        }
    }
    for (a, b, c, out) in [
        (
            "sandstone",
            "cut_sandstone",
            "chiseled_sandstone",
            "sandstone",
        ),
        (
            "red_sandstone",
            "cut_red_sandstone",
            "chiseled_red_sandstone",
            "red_sandstone",
        ),
        ("purpur_block", "purpur_pillar", "purpur_block", "purpur"),
        (
            "quartz_block",
            "quartz_pillar",
            "chiseled_quartz_block",
            "quartz",
        ),
    ] {
        let grid = [
            item(a),
            None,
            None,
            item(b),
            item(c),
            None,
            item(a),
            item(b),
            item(c),
        ];
        assert_eq!(
            table.preview(&grid).unwrap().item.name(),
            format!("{out}_stairs")
        );
    }
    let mut grid = empty;
    for i in [0, 3, 4, 6, 7] {
        grid[i] = item("oak_planks");
    }
    for wrong in [None, item("spruce_planks"), item("oak_slab")] {
        grid[8] = wrong;
        assert!(table.preview(&grid).is_none());
    }
    grid[8] = item("oak_planks");
    grid.swap(0, 2);
    assert!(table.preview(&grid).is_none());
}

#[test]
fn fences_require_two_rows_of_matching_materials_and_the_correct_center() {
    let (book, _) = craftverse_content::default_workshop();
    let block = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&block).unwrap();
    let item = |name: &str| workshop::stack(&format!("craftverse:item:{name}"), 1);
    let mut grid = std::array::from_fn(|_| item("nether_brick"));
    let mut bag = [None];
    assert!(book.craft(&mut grid, &mut bag));
    assert_eq!(bag[0], item("nether_bricks"));
    assert!(grid.iter().all(Option::is_none));
    let empty = std::array::from_fn(|_| None);
    let recipes = serde_json::to_value(table.recipe_book(&empty, &[])).unwrap();
    let fences = recipes
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| {
            r["output"]["item"]
                .as_str()?
                .strip_prefix("craftverse:item:")?
                .strip_suffix("_fence")
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(fences.len(), 14);
    for name in fences {
        if name != "nether_brick" {
            let plank = format!("{name}_planks");
            let gate = item(&format!("{name}_fence_gate"));
            for start in [0, 3] {
                let mut grid = empty.clone();
                for i in [start, start + 3] {
                    grid[i] = item("stick");
                    grid[i + 1] = item(&plank);
                    grid[i + 2] = item("stick");
                }
                let mut mixed = grid.clone();
                mixed[start + 1] = item(if name == "oak" {
                    "birch_planks"
                } else {
                    "oak_planks"
                });
                assert!(table.preview(&mixed).is_none());
                assert_eq!(table.preview(&grid), gate.as_ref(), "{name}");
                let mut bag = [None];
                assert!(table.craft(&mut grid, &mut bag));
                assert_eq!(bag[0], gate);
                assert_eq!(grid, empty);
            }
        }
        let (side, center, count) = if name == "nether_brick" {
            ("nether_bricks".to_owned(), "nether_brick", 6)
        } else {
            (format!("{name}_planks"), "stick", 3)
        };
        let output = workshop::stack(&format!("craftverse:item:{name}_fence"), count);
        for start in [0, 3] {
            let mut grid = empty.clone();
            for row in [start, start + 3] {
                grid[row] = item(&side);
                grid[row + 1] = item(center);
                grid[row + 2] = item(&side);
            }
            let mut invalid = grid.clone();
            invalid[start] = item(if name == "oak" {
                "birch_planks"
            } else {
                "oak_planks"
            });
            assert!(table.preview(&invalid).is_none());
            invalid = grid.clone();
            invalid[start + 1] = item(if center == "stick" {
                "nether_brick"
            } else {
                "stick"
            });
            assert!(table.preview(&invalid).is_none());
            assert_eq!(table.preview(&grid), output.as_ref(), "{name}");
            let mut bag = [None];
            assert!(table.craft(&mut grid, &mut bag));
            assert_eq!(bag[0], output);
            assert_eq!(grid, empty);
        }
    }
}

#[test]
fn torch_recipes_use_a_vertical_column() {
    let (book, _) = craftverse_content::default_workshop();
    let block = "craftverse:block:crafting_table"
        .to_owned()
        .try_into()
        .unwrap();
    let table = book.workbench(&block).unwrap();
    let item = |name: &str| workshop::stack(&format!("craftverse:item:{name}"), 1);
    for fuel in ["charcoal", "coal"] {
        let mut grid = [None, item(fuel), None, item("stick")];
        let mut bag = [None];
        assert!(book.craft(&mut grid, &mut bag));
        assert_eq!(bag[0], workshop::stack("craftverse:item:torch", 4));
        for (ingredients, output) in [
            ([fuel, "stick", "soul_sand"], "soul_torch"),
            ([fuel, "stick", "soul_soil"], "soul_torch"),
            (["copper_nugget", fuel, "stick"], "copper_torch"),
        ] {
            let mut grid = std::array::from_fn(|_| None);
            for (i, name) in ingredients.iter().enumerate() {
                grid[2 + 3 * i] = item(name);
            }
            let mut bag = [None];
            grid.swap(2, 8);
            assert!(table.preview(&grid).is_none());
            grid.swap(2, 8);
            assert!(table.craft(&mut grid, &mut bag));
            assert_eq!(
                bag[0],
                workshop::stack(&format!("craftverse:item:{output}"), 4)
            );
            assert!(grid.iter().all(Option::is_none));
        }
    }
}
