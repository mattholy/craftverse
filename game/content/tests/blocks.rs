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
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[test]
fn official_and_external_states_round_trip_through_the_same_world_palette() {
    blocks::replay(&mut String::new());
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
        assert!(active.registry().block("coast:salt_brick").is_none());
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
    assert!(active.registry().block("coast:salt_brick").is_none());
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
        ("/items/0/id", json!("other:salt")),
        ("/items/1/places/properties/facing", json!("north")),
        ("/items/1/places/id", json!("coast:absent")),
        ("/tags/0/items/0", json!("coast:absent")),
        ("/recipes/0/pattern/any/0/tag", json!("coast:absent")),
        ("/recipes/0/pattern/any/0/count", json!(9)),
        ("/recipes/0/pattern/any", json!([])),
        ("/recipes/0/output/count", json!(5)),
        ("/recipes/0/remainder/count", json!(3)),
        (
            "/recipes/0/output",
            json!({"item":"coast:salt_brick","count":1,"durability":1}),
        ),
        ("/stations/0/slots", json!([1])),
        ("/processes/0/ticks", json!(0)),
        ("/processes/0/station", json!("coast:absent")),
        ("/processes/0/output/count", json!(3)),
        ("/starts/0/items/0/item", json!("craftverse:stone")),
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
    for section in ["recipes", "processes"] {
        let mut conflicting = valid[section][0].clone();
        conflicting["id"] = json!("coast:alternative");
        if section == "recipes" {
            conflicting["pattern"] =
                json!({"fixed":[null,null,{"item":"coast:salt","count":1},null]});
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
        assert!(active.workshop().item("coast:salt").is_none());
        assert!(active.workshop().start("craftverse:starter").is_some());
    }
    assert!(
        active
            .activate(&[ADDON, coast(&[SALT, PRESS])], &select("shore"))
            .is_err()
    );
    let source = base.files.iter().find(|f| f.path == PRESS.path).unwrap();
    for durability in [0, 65] {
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
