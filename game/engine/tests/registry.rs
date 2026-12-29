use craftverse_engine::registry::{Registry, Source};

const PACK: Source = Source {
    path: "wind-brick/manifest.json",
    json: include_str!("../../../mod_sdk/examples/wind-brick/manifest.json"),
};
const BRICK: Source = Source {
    path: "wind-brick/data/blocks/wind_brick.json",
    json: include_str!("../../../mod_sdk/examples/wind-brick/data/blocks/wind_brick.json"),
};

#[test]
fn loads_public_wind_brick_and_keeps_the_first_registration() {
    let mut registry = Registry::default();
    registry.register(PACK, &[BRICK]).unwrap();
    assert_eq!(registry.manifest("workshop").unwrap().version, "0.1.0");
    let duplicate = Source {
        path: "other/manifest.json",
        ..PACK
    };
    let error = registry.register(duplicate, &[BRICK]).unwrap_err();
    assert_eq!(error.path, duplicate.path);
    assert!(error.message.contains(PACK.path));
    assert_eq!(
        registry.block("workshop:wind_brick").unwrap().name,
        "风鸣砖"
    );
}

#[test]
fn rejects_bad_sources_without_partial_registration() {
    let mut registry = Registry::default();
    for json in [
        PACK.json.replace("workshop", "Bad-ID"),
        PACK.json.replace("0.1.0", "1.2"),
        PACK.json.replacen('{', r#"{"extra":0,"#, 1),
        PACK.json.replace("\"format\": 1", "\"format\": 2"),
    ] {
        let err = registry
            .register(
                Source {
                    json: &json,
                    ..PACK
                },
                &[BRICK],
            )
            .unwrap_err();
        assert_eq!(err.path, PACK.path);
    }
    for json in [
        BRICK.json.replace("workshop", "wrong"),
        BRICK.json.replace("workshop", "9bad"),
        BRICK.json.replace("wind_brick", "other"),
        BRICK.json.replacen('{', r#"{"unknown":true,"#, 1),
        BRICK.json.replace("风鸣砖", ""),
    ] {
        let err = registry
            .register(
                PACK,
                &[Source {
                    json: &json,
                    ..BRICK
                }],
            )
            .unwrap_err();
        assert_eq!(err.path, BRICK.path);
    }
    let other = Source {
        path: "copy/wind_brick.json",
        ..BRICK
    };
    let err = registry.register(PACK, &[BRICK, other]).unwrap_err();
    assert_eq!(err.path, other.path);
    assert!(err.message.contains(BRICK.path));
    assert!(registry.block("workshop:wind_brick").is_none());
    registry.register(PACK, &[BRICK]).unwrap();
}
