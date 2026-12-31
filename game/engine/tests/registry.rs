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
    let (palette, _) = registry.palette(&[]).unwrap();
    let draft = serde_json::from_str(r#"{"id":"workshop:wind_brick","properties":{}}"#).unwrap();
    assert!(palette.id("workshop:wind_brick").is_some());
    assert!(palette.resolve_block(&draft).is_none());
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

const COAST: Source = Source {
    path: "coast/manifest.json",
    json: r#"{"format":1,"type":"mod","id":"coast","name":"海岸","version":"1.0.0"}"#,
};
const SALT: Source = Source {
    path: "coast/data/blocks/salt.json",
    json: r#"{"id":"coast:salt","name":"海盐砖"}"#,
};

#[test]
fn remaps_saved_slots_and_preserves_unknown_names_until_the_pack_returns() {
    use craftverse_engine::registry::{RuntimeId, Slot, StableId};
    assert_eq!(std::mem::size_of::<RuntimeId>(), 4);
    let mut original = Registry::default();
    original.register(PACK, &[BRICK]).unwrap();
    original.register(COAST, &[SALT]).unwrap();
    let (first, _) = original.palette(&[]).unwrap();
    let saved = serde_json::to_string(first.names()).unwrap();
    assert_eq!(saved, r#"["coast:salt","workshop:wind_brick"]"#);
    let names: Vec<StableId> = serde_json::from_str(&saved).unwrap();
    let mut partial = Registry::default();
    partial.register(PACK, &[BRICK]).unwrap();
    let (palette, remap) = partial.palette(&names).unwrap();
    assert_eq!(remap[1].index(), 0);
    assert!(matches!(palette.slot(remap[0]), Some(Slot::Missing(id)) if id.as_str()=="coast:salt"));
    assert!(matches!(palette.slot(remap[1]), Some(Slot::Present(b)) if b.name=="风鸣砖"));
    let resaved = serde_json::to_string(palette.names()).unwrap();
    let mut restored = Registry::default();
    restored.register(COAST, &[SALT]).unwrap();
    restored.register(PACK, &[BRICK]).unwrap();
    let names: Vec<StableId> = serde_json::from_str(&resaved).unwrap();
    let (last, mapping) = restored.palette(&names).unwrap();
    assert_eq!(last.names(), first.names());
    assert_eq!(last.id("workshop:wind_brick"), Some(mapping[0]));
    assert!(matches!(last.slot(mapping[1]), Some(Slot::Present(b)) if b.name=="海盐砖"));
    assert!(serde_json::from_str::<StableId>(r#""bad ID""#).is_err());
}

#[test]
fn every_facing_and_brightness_round_trips_through_registered_states() {
    let mut registry = Registry::default();
    registry.register(PACK, &[BRICK]).unwrap();
    let id = "workshop:wind_brick";
    let mut states = Vec::new();
    for facing in ["north", "south", "east", "west", "up", "down"] {
        for brightness in 0..=15 {
            states.push(serde_json::json!({"facing":facing,"brightness":brightness}));
        }
    }
    let json = serde_json::to_string(&states).unwrap();
    registry
        .register_states(
            id,
            Source {
                path: "host/states",
                json: &json,
            },
        )
        .unwrap();
    let registered = registry.states(id).unwrap();
    assert_eq!(registered.len(), 96);
    for state in registered {
        let bytes = serde_json::to_string(state).unwrap();
        assert_eq!(
            registry
                .load_state(
                    id,
                    Source {
                        path: "save",
                        json: &bytes
                    }
                )
                .unwrap(),
            *state
        );
    }
}

#[test]
fn invalid_or_unlisted_states_cannot_enter_the_registry() {
    let mut registry = Registry::default();
    registry.register(PACK, &[BRICK]).unwrap();
    let id = "workshop:wind_brick";
    let north = r#"{"facing":"north","brightness":0}"#;
    for bad in [
        r#"{"facing":"north","brightness":16}"#,
        r#"{"facing":"north","brightness":-1}"#,
        r#"{"facing":"sideways","brightness":0}"#,
        north,
    ] {
        let json = format!("[{north},{bad}]");
        let error = registry
            .register_states(
                id,
                Source {
                    path: "host/states",
                    json: &json,
                },
            )
            .unwrap_err();
        assert_eq!(error.path, "host/states");
        assert!(registry.states(id).is_none());
    }
    registry
        .register_states(
            id,
            Source {
                path: "host/states",
                json: &format!("[{north}]"),
            },
        )
        .unwrap();
    assert!(
        registry
            .load_state(
                id,
                Source {
                    path: "save",
                    json: r#"{"facing":"north","brightness":1}"#
                }
            )
            .is_err()
    );
}

const ROOT: Source = Source {
    path: "workshop/build",
    json: r##"{"id":"workshop:build","members":["#coast:bricks","workshop:wind_brick"]}"##,
};
const GROUP: Source = Source {
    path: "coast/bricks",
    json: r##"{"id":"coast:bricks","members":["#workshop:base","coast:salt"]}"##,
};
const BASE: Source = Source {
    path: "workshop/base",
    json: r#"{"id":"workshop:base","members":["workshop:wind_brick"]}"#,
};

fn two_packs() -> Registry {
    let mut registry = Registry::default();
    registry.register(PACK, &[BRICK]).unwrap();
    registry.register(COAST, &[SALT]).unwrap();
    registry
}

#[test]
fn forward_tag_references_resolve_across_packages_and_deduplicate() {
    let registry = two_packs();
    for files in [[ROOT, GROUP, BASE], [BASE, GROUP, ROOT]] {
        let tags = registry.resolve_tags(&files).unwrap();
        let ids: Vec<_> = tags
            .members("workshop:build")
            .unwrap()
            .iter()
            .map(|id| id.as_str())
            .collect();
        assert_eq!(ids, ["coast:salt", "workshop:wind_brick"]);
    }
    assert!(registry.resolve_tags(&[BASE, BASE]).is_err());
}

#[test]
fn reports_full_chain_even_when_an_inner_tag_sorts_first() {
    let registry = two_packs();
    let err = registry.resolve_tags(&[GROUP, ROOT]).unwrap_err();
    assert_eq!(err.path, GROUP.path);
    assert_eq!(
        err.message,
        "missing tag: #workshop:build -> #coast:bricks -> #workshop:base"
    );
    for (member, reason) in [
        ("coast:absent", "missing block"),
        ("#coast:bricks", "cycle"),
    ] {
        let json = BASE.json.replace("workshop:wind_brick", member);
        let err = registry
            .resolve_tags(&[
                GROUP,
                ROOT,
                Source {
                    json: &json,
                    ..BASE
                },
            ])
            .unwrap_err();
        assert_eq!(err.path, BASE.path);
        assert_eq!(
            err.message,
            format!("{reason}: #workshop:build -> #coast:bricks -> #workshop:base -> {member}")
        );
    }
    let cycle = Source {
        path: "loop",
        json: r##"{"id":"coast:loop","members":["#coast:loop"]}"##,
    };
    assert_eq!(
        registry.resolve_tags(&[cycle]).unwrap_err().message,
        "cycle: #coast:loop -> #coast:loop"
    );
}
