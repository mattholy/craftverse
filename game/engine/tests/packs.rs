use craftverse_engine::{packs::Manifest, registry::Source};
#[test]
fn sdk_manifest_contract() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/packs/manifests.json")).unwrap();
    for group in ["valid", "invalid"] {
        for sample in cases[group].as_array().unwrap() {
            let result = Manifest::parse(Source {
                path: "manifest.json",
                json: &sample.to_string(),
            });
            assert_eq!(result.is_ok(), group == "valid", "{sample}: {result:?}");
        }
    }
}

use craftverse_engine::packs::{Lock, Package, ResolveError, resolve};
use std::collections::BTreeMap;

fn package(json: &str) -> Package<'_> {
    Package {
        source: "local",
        digest: "test-digest",
        manifest: json,
        files: &[],
    }
}
fn roots(ids: &[&str]) -> BTreeMap<String, String> {
    ids.iter().map(|&id| (id.into(), "*".into())).collect()
}
const A: &str = r#"{"format":1,"type":"mod","id":"a","name":"A","version":"1.0.0","dependencies":{"b":"^1.0.0"}}"#;
const B: &str = r#"{"format":1,"type":"mod","id":"b","name":"B","version":"1.2.0"}"#;
const C: &str = r#"{"format":1,"type":"resource","id":"c","name":"C","version":"1.0.0","dependencies":{"b":"~1.2.0"}}"#;

#[test]
fn deterministic_lock_backtracks_and_pins_exact_versions() {
    let high = B.replace("1.2.0", "1.10.0");
    let patch = B.replace("1.2.0", "1.2.3");
    let incompatible = B
        .replace("1.2.0", "1.11.0")
        .replace('}', r#","engine":"^9.0.0"}"#);
    let mut lib = [A, B, C, &high, &patch, &incompatible].map(package);
    let lock = resolve(&lib, &roots(&["a", "c"])).unwrap();
    assert_eq!(
        lock.packages
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["b", "a", "c"]
    );
    assert_eq!(lock.packages[0].version, "1.2.3");
    assert_eq!(lock.extensions().len(), 2);
    assert_eq!(lock.extensions()[0].digest, "test-digest");
    lib.reverse();
    let bytes = serde_json::to_vec(&lock).unwrap();
    assert_eq!(serde_json::from_slice::<Lock>(&bytes).unwrap(), lock);
    assert_eq!(
        bytes,
        serde_json::to_vec(&resolve(&lib, &roots(&["c", "a"])).unwrap()).unwrap()
    );
    assert_eq!(
        resolve(&lib, &roots(&["a"])).unwrap().packages[0].version,
        "1.10.0"
    );
    assert_eq!(
        resolve(&lib, &BTreeMap::from([("b".into(), "1.2.0".into())]))
            .unwrap()
            .packages[0]
            .version,
        "1.2.0"
    );
}

#[test]
fn errors_are_distinct_and_bad_candidates_can_be_skipped() {
    let cycle = B.replace('}', r#","dependencies":{"a":"*"}}"#);
    let conflict = B.replace('}', r#","conflicts":{"a":"=1.0.0"}}"#);
    let bad = B.replace("1.2.0", "2.0.0");
    let solve = |items: &[Package<'_>]| resolve(items, &roots(&["a"]));
    assert_eq!(solve(&[package(A)]), Err(ResolveError::Missing("b".into())));
    assert_eq!(
        solve(&[A, &bad].map(package)),
        Err(ResolveError::Version("b".into()))
    );
    assert_eq!(
        solve(&[A, &cycle].map(package)),
        Err(ResolveError::Cycle("a".into()))
    );
    assert_eq!(
        solve(&[&conflict, A].map(package)),
        Err(ResolveError::Conflict("b".into(), "a".into()))
    );
    assert_eq!(
        solve(&[A, B, B].map(package)),
        Err(ResolveError::Duplicate("b".into()))
    );
    for unusable in [cycle, conflict] {
        let high = unusable.replace("1.2.0", "1.3.0");
        assert_eq!(
            solve(&[A, &high, B].map(package)).unwrap().packages[0].version,
            "1.2.0"
        );
    }
}

use craftverse_engine::packs::{Active, LoadError};
const WIND: &str = include_str!("../../../tests/fixtures/packs/wind-brick/manifest.json");
const BRICK: Source = Source {
    path: "data/blocks/wind_brick.json",
    json: include_str!("../../../tests/fixtures/packs/wind-brick/data/blocks/wind_brick.json"),
};
fn with_files<'a>(manifest: &'a str, files: &'a [Source<'a>]) -> Package<'a> {
    Package {
        files,
        ..package(manifest)
    }
}

#[test]
fn failed_stages_keep_old_registry_and_selection() {
    let mut active = Active::default();
    active
        .activate(&[with_files(WIND, &[BRICK])], &roots(&["workshop"]))
        .unwrap();
    let old = active.lock().clone();
    let bad_path = Source {
        path: "data/blocks/../stone.json",
        json: "{}",
    };
    let script = B.replace(
        '}',
        r#","script":{"entry":"scripts/main.wasm","capabilities":[]}}"#,
    );
    let assert_preserved = |active: &Active| {
        assert_eq!(active.lock(), &old);
        assert!(
            active
                .registry()
                .block("workshop:block:wind_brick")
                .is_some()
        );
        assert!(active.registry().manifest("b").is_none());
    };
    let mut attempt = |lib: &[Package<'_>]| {
        let error = active.activate(lib, &roots(&["a"])).unwrap_err();
        assert_preserved(&active);
        error
    };
    assert!(matches!(
        attempt(&[package("{")]),
        LoadError::Resolve(ResolveError::Manifest(_))
    ));
    assert!(matches!(
        attempt(&[package(A)]),
        LoadError::Resolve(ResolveError::Missing(_))
    ));
    assert!(matches!(
        attempt(&[package(A), package(&script)]),
        LoadError::Script {
            fault: craftverse_engine::mod_host::Fault::Denied,
            ..
        }
    ));
    assert!(matches!(
        attempt(&[with_files(A, &[bad_path]), package(B)]),
        LoadError::InvalidFile { .. }
    ));
    // b registers successfully in staging before a tries to claim another namespace.
    assert!(matches!(
        attempt(&[with_files(A, &[BRICK]), package(B)]),
        LoadError::Register(_)
    ));
    let mut changed = with_files(WIND, &[BRICK]);
    changed.digest = "different";
    assert_eq!(
        active.restore(&[changed], &old),
        Err(LoadError::LockMismatch)
    );
    assert_preserved(&active);
    active.activate(&[], &roots(&[])).unwrap();
    assert!(
        active
            .registry()
            .block("workshop:block:wind_brick")
            .is_none()
    );
    let update = WIND.replace("0.1.0", "0.2.0");
    active
        .restore(&[with_files(WIND, &[BRICK]), package(&update)], &old)
        .unwrap();
    assert_preserved(&active);
}

use craftverse_engine::packs::{Origin, Profile};

const KEY: &str = "workshop:block:wind_brick";
const TILE: Source = Source {
    path: "assets/textures.json",
    json: r#"{"workshop:block:wind_brick":{"width":1,"height":1,"rgba":[1,0,0,255]}}"#,
};
const SETTING: Source = Source {
    path: "config.json",
    json: r#"{"workshop:setting:volume":3}"#,
};
const SEA: &str = r#"{"format":1,"type":"resource","id":"sea","name":"Sea","version":"1.0.0","dependencies":{"workshop":"*"}}"#;
const KIT: &str = r#"{"format":1,"type":"modpack","id":"kit","name":"Kit","version":"1.0.0","dependencies":{"sea":"*"}}"#;
const GLOW: &str = r#"{"format":1,"type":"shader","id":"glow","name":"Glow","version":"1.0.0","graph":"effects.json"}"#;
const FX: Source = Source {
    path: "effects.json",
    json: r#"{"passes":[{"op":"bloom","input":"color","output":"glow"}]}"#,
};

#[test]
fn profile_priorities_and_unload_reveal_real_pixels_and_origins() {
    let mut active = Active::default();
    let blue = SEA.replace("sea", "blue");
    let sea = [Source {
        json: &TILE.json.replace("[1,", "[2,"),
        ..TILE
    }];
    let sky = [Source {
        json: &TILE.json.replace("[1,", "[3,"),
        ..TILE
    }];
    let kit = [Source {
        json: r#"{"workshop:setting:volume":7}"#,
        ..SETTING
    }];
    let lib = [
        with_files(WIND, &[BRICK, TILE, SETTING]),
        with_files(SEA, &sea),
        with_files(&blue, &sky),
        with_files(KIT, &kit),
        with_files(GLOW, &[FX]),
    ];
    let mut profile = Profile {
        priority: vec!["sea".into(), "blue".into()],
        ..Profile::default()
    };
    let enabled = roots(&["kit", "blue", "glow"]);
    active.activate_with(&lib, &enabled, &profile).unwrap();
    let slot = active.layers().textures().slot(KEY);
    let check = |active: &Active, pixel: u8, providers: &[&str], setting: i32, origin: Origin| {
        assert_eq!(active.layers().providers(KEY), providers);
        assert_eq!(
            active.layers().textures().texture(slot).rgba,
            [pixel, 0, 0, 255]
        );
        assert_eq!(
            active.layers().setting("workshop:setting:volume"),
            Some(&(setting.into(), origin))
        );
        assert!(active.registry().block(KEY).is_some());
        assert!(active.registry().manifest("kit").is_none());
    };
    check(
        &active,
        3,
        &["workshop", "sea", "blue"],
        7,
        Origin::Pack("kit".into()),
    );
    assert_eq!(active.layers().shader(), Some(("glow", FX.json)));
    let lock = active.lock().clone();
    profile.priority.reverse();
    profile.settings.insert(
        "workshop:setting:volume".to_string().try_into().unwrap(),
        9.into(),
    );
    active.restore_with(&lib, &lock, &profile).unwrap();
    check(&active, 2, &["workshop", "blue", "sea"], 9, Origin::User);
    active.activate(&lib, &roots(&["workshop"])).unwrap();
    check(
        &active,
        1,
        &["workshop"],
        3,
        Origin::Pack("workshop".into()),
    );
    assert_eq!(active.layers().shader(), None);
    assert_eq!(lock.extensions(), active.lock().extensions());
}

#[test]
fn invalid_overlays_and_executable_modpacks_cannot_publish() {
    let base = with_files(WIND, &[BRICK, TILE, SETTING]);
    let mut active = Active::default();
    active.activate(&[base], &roots(&["workshop"])).unwrap();
    let before = active.lock().clone();
    let other = GLOW.replace("glow", "other");
    let bad = Source { json: "{}", ..FX };
    let broken = Source {
        json: r#"{"workshop:block:wind_brick":{"width":2,"height":1,"rgba":[1,2,3,4]}}"#,
        ..TILE
    };
    for result in [
        active.activate(&[base, with_files(SEA, &[broken])], &roots(&["sea"])),
        active.activate(&[with_files(GLOW, &[bad])], &roots(&["glow"])),
        active.activate(&[package(GLOW)], &roots(&["glow"])),
        active.activate(
            &[with_files(GLOW, &[FX]), with_files(&other, &[FX])],
            &roots(&["glow", "other"]),
        ),
        active.activate(
            &[
                base,
                package(SEA),
                with_files(
                    KIT,
                    &[Source {
                        path: "scripts/main.wasm",
                        json: "",
                    }],
                ),
            ],
            &roots(&["kit"]),
        ),
        active.activate(
            &[
                base,
                package(SEA),
                with_files(
                    KIT,
                    &[Source {
                        json: r#"{"workshop:setting:volume":"bad"}"#,
                        ..SETTING
                    }],
                ),
            ],
            &roots(&["kit"]),
        ),
    ] {
        assert!(matches!(result, Err(LoadError::InvalidFile { .. })))
    }
    assert_eq!(active.lock(), &before);
    assert_eq!(active.layers().providers(KEY), ["workshop"]);
    assert_eq!(active.layers().shader(), None);
}
