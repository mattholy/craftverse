//! Exercise recipe scopes through package activation, without injecting registrations.
use craftverse_engine::{
    inventory::{Slot, Stack},
    packs::{Active, LoadError, Package},
    registry::{Source, StableId},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const BENCH: &str = "coast:block:salt_brick";
const SALT: &str = "coast:item:salt";
const WRAP: &str = "coast:item:wrap";
const BRICK: &str = "coast:item:salt_brick";

fn id(name: &str) -> StableId {
    name.to_owned().try_into().unwrap()
}

fn stack(item: &str, count: u16) -> Slot {
    Some(Stack {
        item: id(item),
        count: count.try_into().unwrap(),
        durability: None,
    })
}

fn recipe(name: &str, pattern: Value) -> Value {
    json!({"id": format!("coast:recipe:{name}"), "pattern": pattern, "output": stack(BRICK,1)})
}

fn coast(recipes: Value) -> Value {
    let items = [SALT, WRAP, BRICK].map(|id| json!({"id":id,"limit":64}));
    json!({
        "format": 1,
        "items": items,
        "tags": [{"id":"coast:tag:either","items":[SALT,WRAP]}],
        "blockUses": [{"block":BENCH,"kind":"crafting"}],
        "recipes": recipes
    })
}

fn load(active: &mut Active, data: Value, addon: Option<Package<'_>>) -> Result<(), LoadError> {
    let data = data.to_string();
    let base = Package {
        source: "file:coast",
        digest: if active.lock().packages.is_empty() {
            "initial"
        } else {
            "replacement"
        },
        manifest: include_str!("../../../tests/fixtures/packs/salt-brick/manifest.json"),
        files: &[
            Source {
                path: "data/blocks/salt_brick.json",
                json: include_str!(
                    "../../../tests/fixtures/packs/salt-brick/data/blocks/salt_brick.json"
                ),
            },
            Source {
                path: "data/workshop.json",
                json: &data,
            },
        ],
    };
    let mut roots = BTreeMap::from([("coast".into(), "*".into())]);
    if let Some(extra) = addon {
        roots.insert("bay".into(), "*".into());
        active.activate(&[extra, base], &roots)
    } else {
        active.activate(&[base], &roots)
    }
}

#[test]
fn shapeless_size_limits_apply_to_listing_filling_and_crafting() {
    let recipes: Vec<_> = (1..=9)
        .map(|n| recipe(&format!("pile_{n}"), json!({"any":vec![stack(SALT,1);n]})))
        .collect();
    let mut active = Active::default();
    load(&mut active, coast(json!(recipes)), None).unwrap();
    let book = active.workshop();
    let bench_id = id(BENCH);
    let bench = book.workbench(&bench_id).unwrap();
    let mut personal = Default::default();
    let mut grid = Default::default();
    let mut bag = [stack(SALT, 9)];
    assert_eq!(book.recipe_book(&personal, &bag).len(), 4);
    let entries = serde_json::to_value(bench.recipe_book(&grid, &bag)).unwrap();
    assert_eq!(entries.as_array().unwrap().len(), 9);
    for entry in entries.as_array().unwrap() {
        assert_eq!(entry["inputs"].as_array().unwrap().len(), 9);
        assert_eq!(entry["available"], true);
    }
    let large = id("coast:recipe:pile_9");
    assert!(book.place_recipe(&large, &mut personal, &mut bag).is_none());
    assert_eq!(bag, [stack(SALT, 9)]);
    assert!(personal.iter().all(Option::is_none));
    bench.place_recipe(&large, &mut grid, &mut bag).unwrap();
    assert!(grid.iter().all(|slot| slot == &stack(SALT, 1)));
    assert!(bench.craft(&mut grid, &mut bag));
    assert_eq!(bag, [stack(BRICK, 1)]);
    assert!(grid.iter().all(Option::is_none));
}

#[test]
fn nine_tagged_inputs_preserve_the_only_exact_choice_and_reserve_both_products() {
    let mut needs = vec![json!({"tag":"coast:tag:either","count":2}); 8];
    needs.push(json!(stack(SALT, 2)));
    let mut rule = recipe("mixed", json!({"any":needs}));
    rule["remainder"] = json!(stack(WRAP, 1));
    let mut active = Active::default();
    load(&mut active, coast(json!([rule])), None).unwrap();
    let bench_id = id(BENCH);
    let bench = active.workshop().workbench(&bench_id).unwrap();
    let mixed = id("coast:recipe:mixed");
    let mut grid: [Slot; 9] = Default::default();
    let mut bag = [stack(SALT, 1), stack(WRAP, 7), stack(WRAP, 9)];
    let before = bag.clone();
    assert!(bench.place_recipe(&mixed, &mut grid, &mut bag).is_none());
    assert_eq!(bag, before);
    assert!(grid.iter().all(Option::is_none));

    bag[0] = stack(SALT, 2);
    bench.place_recipe(&mixed, &mut grid, &mut bag).unwrap();
    assert!(bag.iter().all(Option::is_none));
    // The broad tag matches salt too. A greedy first choice would strand the last ingredient.
    let exact = grid.iter().position(|s| s == &stack(SALT, 2)).unwrap();
    grid.swap(0, exact);
    assert_eq!(bench.preview(&grid), stack(BRICK, 1).as_ref());
    let before = grid.clone();
    assert!(!bench.craft(&mut grid, &mut bag[..1]));
    assert_eq!(grid, before);
    assert!(bag.iter().all(Option::is_none));
    assert!(bench.craft(&mut grid, &mut bag));
    assert_eq!(bag, [stack(BRICK, 1), stack(WRAP, 1), None]);
    assert!(grid.iter().all(Option::is_none));
}

#[test]
fn translation_and_horizontal_mirroring_preserve_holes_and_do_not_rotate() {
    let a = stack(SALT, 1);
    let b = stack(WRAP, 1);
    let shape = recipe("corner", json!({"fixed":[a,b,a,null]}));
    let mut active = Active::default();
    load(&mut active, coast(json!([shape])), None).unwrap();
    let book = active.workshop();
    let bench_id = id(BENCH);
    let table = book.workbench(&bench_id).unwrap();
    let expected = stack(BRICK, 1);
    assert_eq!(
        book.preview(&[b.clone(), a.clone(), None, a.clone()]),
        expected.as_ref()
    );
    assert!(
        book.preview(&[a.clone(), a.clone(), None, b.clone()])
            .is_none()
    );
    let mut mirrored =
        serde_json::from_value(json!([null, null, null, null, b, a, null, null, a])).unwrap();
    assert_eq!(table.preview(&mirrored), expected.as_ref());
    mirrored[7] = b.clone();
    assert!(table.preview(&mirrored).is_none());
    mirrored[7] = None;
    let mut bag = [None];
    assert!(table.craft(&mut mirrored, &mut bag));
    assert_eq!(bag, [expected]);
    assert!(mirrored.iter().all(Option::is_none));

    let other = recipe(
        "mirror",
        json!({"fixed":[null,null,null,null,b,a,null,null,a]}),
    );
    assert!(matches!(
        load(&mut active, coast(json!([shape, other])), None),
        Err(LoadError::Workshop { .. })
    ));
}

#[test]
fn ninth_ingredient_distinguishes_products_and_conflicts_across_patterns() {
    let mut cells = vec![stack(SALT, 1); 9];
    let full = recipe("full", json!({"fixed":cells}));
    cells[8] = stack(WRAP, 1);
    let mut last = recipe("last", json!({"fixed":cells}));
    last["output"] = json!(stack(BRICK, 2));
    let mut active = Active::default();
    load(&mut active, coast(json!([full, last])), None).unwrap();
    let bench_id = id(BENCH);
    let table = active.workshop().workbench(&bench_id).unwrap();
    let mut grid: [Slot; 9] = cells.try_into().unwrap();
    assert_eq!(table.preview(&grid), stack(BRICK, 2).as_ref());
    grid[8] = None;
    assert!(table.preview(&grid).is_none());
    grid[8] = stack(SALT, 1);
    assert_eq!(table.preview(&grid), stack(BRICK, 1).as_ref());

    let mut wildcard = last.clone();
    wildcard["pattern"]["fixed"][8] = json!({"tag":"coast:tag:either","count":2});
    let any = recipe("any", json!({"any":wildcard["pattern"]["fixed"]}));
    let mut second = full.clone();
    second["pattern"] = json!({"any":full["pattern"]["fixed"]});
    for definitions in [
        json!([full, wildcard]),
        json!([any, full]),
        json!([second, any]),
    ] {
        assert!(matches!(
            load(&mut active, coast(definitions), None),
            Err(LoadError::Workshop { .. })
        ));
    }
}

#[test]
fn malformed_grids_and_false_stations_cannot_replace_a_working_catalog() {
    let salt = stack(SALT, 1);
    let mut good = recipe(
        "bench",
        json!({"fixed":[salt,null,null,null,null,null,null,null,null]}),
    );
    let mut active = Active::default();
    load(&mut active, coast(json!([good])), None).unwrap();
    let prior = active.lock().clone();
    assert!(
        active
            .workshop()
            .preview(&[salt.clone(), None, None, None])
            .is_none()
    );
    let mut invalid = Vec::new();
    for n in [0, 1, 2, 3, 5, 6, 7, 8, 10] {
        invalid.push(json!({"fixed":vec![salt.clone();n]}));
    }
    invalid.extend([
        json!({"fixed":[null,null,null,null]}),
        json!({"fixed":vec![Value::Null;9]}),
        json!({"any":[]}),
        json!({"any":vec![salt;10]}),
    ]);
    let reject = |data: Value, active: &mut Active| {
        assert!(
            matches!(
                load(active, data.clone(), None),
                Err(LoadError::Workshop { .. })
            ),
            "{data}"
        );
        assert_eq!(active.lock(), &prior);
    };
    for pattern in invalid {
        reject(coast(json!([recipe("bad", pattern)])), &mut active);
    }
    for station in [SALT, "coast:block:missing", "coast:station:press", BENCH] {
        good["workbench"] = json!(station);
        let mut data = coast(json!([good]));
        if station == BENCH {
            data["blockUses"] = json!([{"block":BENCH,"kind":"storage","slots":9}]);
        }
        reject(data, &mut active);
    }
    let mut grid: [Slot; 9] = Default::default();
    grid[8] = stack(SALT, 1);
    let mut bag = [None];
    assert!(
        active
            .workshop()
            .workbench(&id(BENCH))
            .unwrap()
            .craft(&mut grid, &mut bag)
    );
    assert_eq!(bag, [stack(BRICK, 1)]);
}

#[test]
fn addon_recipe_can_share_a_pattern_only_on_a_different_workbench() {
    let bay = "bay:block:brick";
    let mut base = recipe("base", json!({"any":[stack(SALT,1)]}));
    base["workbench"] = json!(BENCH);
    let mut addon = json!({
        "format":1, "blockUses":[{"block":bay, "kind":"crafting"}],
        "recipes":[{"id":"bay:recipe:wrap","workbench":bay,"pattern":base["pattern"],"output":stack(WRAP,1)}]
    });
    let mut active = Active::default();
    let activate = |active: &mut Active, addon: &Value| {
        let data = addon.to_string();
        load(
            active,
            coast(json!([base])),
            Some(Package {
                manifest: r#"{"format":1,"type":"mod","id":"bay","name":"Bay","version":"1.0.0","dependencies":{"coast":"*"}}"#,
                source: "file:bay",
                digest: "bay-fixture",
                files: &[
                    Source {
                        path: "data/blocks/brick.json",
                        json: include_str!(
                            "../../../tests/fixtures/packs/bay/data/blocks/brick.json"
                        ),
                    },
                    Source {
                        path: "data/workshop.json",
                        json: &data,
                    },
                ],
            }),
        )
    };
    activate(&mut active, &addon).unwrap();
    let prior = active.lock().clone();
    addon["recipes"][0]["workbench"] = json!(BENCH);
    assert!(matches!(
        activate(&mut active, &addon),
        Err(LoadError::Workshop { .. })
    ));
    addon["recipes"][0]
        .as_object_mut()
        .unwrap()
        .remove("workbench");
    assert!(matches!(
        activate(&mut active, &addon),
        Err(LoadError::Workshop { .. })
    ));
    assert_eq!(active.lock(), &prior);
    let book = active.workshop();
    let mut personal = Default::default();
    let mut bag = [stack(SALT, 1)];
    let extra = id("bay:recipe:wrap");
    assert!(book.recipe_book(&personal, &bag).is_empty());
    assert!(book.place_recipe(&extra, &mut personal, &mut bag).is_none());
    let bench_id = id(BENCH);
    let coast = book.workbench(&bench_id).unwrap();
    let mut grid = Default::default();
    assert!(coast.place_recipe(&extra, &mut grid, &mut bag).is_none());
    let bay_id = id(bay);
    let other = book.workbench(&bay_id).unwrap();
    other.place_recipe(&extra, &mut grid, &mut bag).unwrap();
    assert_eq!(coast.preview(&grid), stack(BRICK, 1).as_ref());
    assert_eq!(other.preview(&grid), stack(WRAP, 1).as_ref());
    assert!(other.craft(&mut grid, &mut bag));
    assert_eq!(bag, [stack(WRAP, 1)]);
}

#[test]
fn filling_a_tagged_cell_makes_room_for_displaced_materials() {
    let rule = recipe(
        "reuse",
        json!({"any":[{"tag":"coast:tag:either","count":1}]}),
    );
    let mut active = Active::default();
    load(&mut active, coast(json!([rule])), None).unwrap();
    let book = active.workshop();
    let target = id("coast:recipe:reuse");
    let mut grid = [None, None, None, stack(WRAP, 1)];
    let mut bag = [stack(SALT, 64)];
    // Choosing salt first would strand the wrap in a full backpack.
    assert_eq!(
        serde_json::to_value(book.recipe_book(&grid, &bag)).unwrap()[0]["available"],
        true
    );
    book.place_recipe(&target, &mut grid, &mut bag).unwrap();
    assert_eq!(grid, [stack(WRAP, 1), None, None, None]);
    assert_eq!(bag, [stack(SALT, 64)]);

    grid[0] = stack(BRICK, 1);
    let before = (grid.clone(), bag.clone());
    assert!(book.place_recipe(&target, &mut grid, &mut bag).is_none());
    assert_eq!((&grid, &bag), (&before.0, &before.1));

    // One of the two salt stacks can be emptied to return the brick.
    let mut split = [stack(SALT, 64), stack(SALT, 1)];
    book.place_recipe(&target, &mut grid, &mut split).unwrap();
    assert_eq!(grid, [stack(SALT, 1), None, None, None]);
    assert_eq!(split, [stack(SALT, 64), stack(BRICK, 1)]);
}
