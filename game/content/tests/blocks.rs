//! The same mutations run through the standalone SDK in scripts/package.py.
#[path = "fixtures/blocks.rs"]
mod fixtures;

use craftverse_content::official_package;
use craftverse_engine::{
    packs::{Active, Package},
    registry::Source,
};
use fixtures::{SALT, coast, roots};
use serde_json::Value;
use std::collections::BTreeMap;

#[test]
fn official_and_external_states_round_trip_through_the_same_world_palette() {
    fixtures::replay(&mut String::new());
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
        .find(|s| s.path == "data/blocks/lamp.json")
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
