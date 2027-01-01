//! Compare the actual state mappings on native hosts and WASM.
use craftverse_content::official_package;
use craftverse_engine::{
    packs::{Active, Package},
    physics::Shape,
    registry::{MaterialQueue, Model, Source, StateRef},
};
use std::collections::BTreeMap;
use std::fmt::Write;

pub const SALT: Source = Source {
    path: "data/blocks/salt_brick.json",
    json: include_str!("../../../../tests/fixtures/packs/salt-brick/data/blocks/salt_brick.json"),
};

pub fn coast<'a>(files: &'a [Source<'a>]) -> Package<'a> {
    Package {
        manifest: include_str!("../../../../tests/fixtures/packs/salt-brick/manifest.json"),
        source: "file:coast",
        digest: "fixture-coast",
        files,
    }
}

pub fn roots() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("coast".into(), "*".into()),
        ("craftverse".into(), "*".into()),
    ])
}

pub fn replay(output: &mut String) {
    let base = official_package("fixture-base");
    let pack = coast(&[SALT]);
    let mut both = Active::default();
    both.activate(&[base, pack], &roots()).unwrap();
    let mut other = Active::default();
    other.activate(&[pack, base], &roots()).unwrap();
    assert_eq!(both.lock(), other.lock());
    let missing = "coast:block:absent".to_string().try_into().unwrap();
    let (palette, remap) = both
        .registry()
        .palette(std::slice::from_ref(&missing))
        .unwrap();
    let (reversed, _) = other.registry().palette(&[]).unwrap();
    assert_eq!(reversed.names().len(), 1312);
    let mut checked = 0;
    for id in reversed.names() {
        let def = both
            .registry()
            .block(id.as_str())
            .unwrap()
            .definition
            .as_ref()
            .unwrap();
        for (properties, brightness) in def.states() {
            let state = StateRef {
                id: id.clone(),
                properties: properties.clone(),
            };
            let bytes = serde_json::to_vec(&state).unwrap();
            let saved = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(state, saved);
            let loaded = reversed.resolve_block(&saved).unwrap();
            assert_eq!(loaded.brightness, *brightness);
            assert_eq!(loaded.definition, def);
            assert_eq!(palette.id(id.as_str()), Some(loaded.id));
            writeln!(
                output,
                "block {} {} {} {:?} {:?} {:?}",
                loaded.id.index(),
                std::str::from_utf8(&bytes).unwrap(),
                loaded.brightness.level(),
                def.color,
                def.queue,
                def.collision
            )
            .unwrap();
            checked += 1;
        }
    }
    assert_eq!(checked, 4347);
    assert_eq!(palette.id("coast:block:absent"), Some(remap[0]));
    assert!(
        palette
            .resolve_block(&StateRef {
                id: missing,
                properties: Default::default()
            })
            .is_none()
    );
    let mut state: StateRef = serde_json::from_str(
        r#"{"id":"coast:block:salt_brick","properties":{"finish":"polished","facing":"east"}}"#,
    )
    .unwrap();
    let salt = palette.resolve_block(&state).unwrap();
    assert_eq!(salt.definition.model, Model::Cube);
    assert_eq!(salt.definition.color, [184, 223, 228]);
    assert_eq!(salt.definition.queue, MaterialQueue::Translucent);
    assert_eq!(salt.definition.collision, Shape::Full);
    assert_eq!(salt.brightness.level(), 6);
    state.properties.insert("facing".into(), "north".into());
    assert!(palette.resolve_block(&state).is_none());
    let water = both
        .registry()
        .block("craftverse:block:water")
        .unwrap()
        .definition
        .as_ref()
        .unwrap();
    assert_eq!(water.collision, Shape::Empty);
    let lamp = both
        .registry()
        .block("craftverse:block:glowstone")
        .unwrap()
        .definition
        .as_ref()
        .unwrap();
    assert_eq!(lamp.states()[&lamp.initial].level(), 15);

    // Replacing a different world's selection must not affect the borrowed palette.
    other
        .activate(&[pack], &BTreeMap::from([("coast".into(), "*".into())]))
        .unwrap();
    assert!(
        other
            .registry()
            .block("craftverse:block:glowstone")
            .is_none()
    );
    let saved_lamp = StateRef {
        id: "craftverse:block:glowstone".to_string().try_into().unwrap(),
        properties: lamp.initial.clone(),
    };
    other
        .activate(
            &[base],
            &BTreeMap::from([("craftverse".into(), "*".into())]),
        )
        .unwrap();
    let (solo, _) = other.registry().palette(&[]).unwrap();
    let original = palette.resolve_block(&saved_lamp).unwrap();
    let remapped = solo.resolve_block(&saved_lamp).unwrap();
    assert_ne!(original.id, remapped.id);
    assert_eq!(original.definition, remapped.definition);
    assert_eq!(original.brightness, remapped.brightness);
    assert!(solo.id("coast:block:salt_brick").is_none());
}
