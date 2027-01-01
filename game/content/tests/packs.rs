#[path = "fixtures/packs/mod.rs"]
mod fixtures;
use craftverse_engine::{
    packs::{Active, LoadError, ResolveError},
    registry::Source,
    terrain::dimensions::Catalog,
};
use fixtures::{library, roots};
use std::collections::BTreeMap;

#[test]
fn data_mods_share_one_habitat_and_spawn_in_an_external_dimension() {
    let mut output = String::new();
    fixtures::replay(&mut output);
    println!("{output}");
    let [base, sage, amber, trail] = library();
    let mut active = Active::default();
    active
        .activate(
            &[base],
            &BTreeMap::from([("craftverse".into(), "*".into())]),
        )
        .unwrap();
    assert_eq!(
        active.catalog().manifest(),
        craftverse_content::catalog().manifest()
    );
    active.activate(&library(), &roots()).unwrap();
    // Also reverse raw recipe input below the dependency sorter.
    let frozen = Catalog::freeze([
        ("trail", trail.files[0].json),
        ("sage", sage.files[0].json),
        ("amber", amber.files[0].json),
        craftverse_content::OFFICIAL,
    ])
    .unwrap();
    assert_eq!(frozen.manifest(), active.catalog().manifest());
}

#[test]
fn world_failures_leave_the_whole_previous_selection_intact() {
    let mut active = Active::default();
    active.activate(&library(), &roots()).unwrap();
    let before = active.catalog().manifest();
    let lock = active.lock().clone();
    let [base, sage, amber, trail] = library();
    let check = |active: &Active| {
        assert_eq!(active.lock(), &lock);
        assert_eq!(active.catalog().manifest(), before);
        assert!(active.registry().manifest("trail").is_some());
    };
    assert_eq!(
        active.activate(&[base, amber, trail], &roots()),
        Err(LoadError::Resolve(ResolveError::Missing("sage".into())))
    );
    check(&active);
    let mut recipe: serde_json::Value = serde_json::from_str(trail.files[0].json).unwrap();
    let template = recipe["templates"][0].clone();
    let mut invalid = vec![];
    for y in [-1025, 3071, 3072, i64::MAX] {
        let mut copy = template.clone();
        copy["spawn"][1] = y.into();
        invalid.push(vec![copy]);
    }
    for (key, value) in [
        ("start", "trail:world:missing"),
        ("id", "sage:template:hike"),
    ] {
        let mut copy = template.clone();
        copy[key] = value.into();
        invalid.push(vec![copy]);
    }
    for (key, value) in [
        ("dimension", "sage:dimension:unknown"),
        ("id", "trail:world:home"),
    ] {
        let mut copy = template.clone();
        copy["instances"][1][key] = value.into();
        invalid.push(vec![copy]);
    }
    invalid.push(vec![template.clone(), template]);
    for templates in invalid {
        recipe["templates"] = templates.into();
        let files = [Source {
            json: &recipe.to_string(),
            ..trail.files[0]
        }];
        let bad = craftverse_engine::packs::Package {
            files: &files,
            ..trail
        };
        assert!(matches!(
            active.activate(&[base, sage, amber, bad], &roots()),
            Err(LoadError::World(_))
        ));
        check(&active);
    }
    let mut manifest: serde_json::Value = serde_json::from_str(trail.manifest).unwrap();
    manifest["dependencies"]
        .as_object_mut()
        .unwrap()
        .remove("sage");
    let mut explicit = roots();
    explicit.insert("sage".into(), "*".into());
    let bad = craftverse_engine::packs::Package {
        manifest: &manifest.to_string(),
        ..trail
    };
    assert!(matches!(
        active.activate(&[base, sage, amber, bad], &explicit),
        Err(LoadError::World(_))
    ));
    check(&active);
}

#[test]
fn world_archive_requires_the_same_mod_digests_after_reload() {
    use craftverse_engine::{
        save::{Archive, Error, MemoryStore, Session},
        terrain::Generator,
    };
    let mut active = Active::default();
    active.activate(&library(), &roots()).unwrap();
    let lock = active.lock().clone();
    let world =
        craftverse_engine::registry::StableId::try_from("demo:save:trek".to_owned()).unwrap();
    let mut store = MemoryStore::default();
    {
        let mut session = Session::new(
            world.clone(),
            active.catalog(),
            "trail:template:hike".to_owned().try_into().unwrap(),
            Generator::new(42),
            lock.extensions(),
            |_| active.registry().palette(&[]).unwrap().0,
        )
        .unwrap();
        session.get_mut("trail:world:ridge").unwrap().1.tick = 26;
        session.commit(&mut store, |_, _, _| Ok(None)).unwrap();
    }
    let mut reopened = Active::default();
    reopened.restore(&library(), &lock).unwrap();
    let mut wrong = reopened.lock().extensions();
    wrong
        .iter_mut()
        .find(|e| e.namespace == "sage")
        .unwrap()
        .digest = "changed".into();
    assert!(
        matches!(Archive::latest(&store,&world,reopened.catalog(),&wrong),Err(Error::DependencyMismatch(id)) if id=="sage")
    );
    let archive = Archive::latest(
        &store,
        &world,
        reopened.catalog(),
        &reopened.lock().extensions(),
    )
    .unwrap()
    .unwrap();
    let restored = archive
        .restore(
            reopened.catalog(),
            reopened.registry(),
            |_, _, _| unreachable!(),
        )
        .unwrap();
    assert_eq!(restored.get("trail:world:ridge").unwrap().1.tick, 26);
}

#[test]
fn duplicate_world_definitions_and_zero_weights_roll_back() {
    let mut active = Active::default();
    let [base, sage, amber, trail] = library();
    active
        .activate(
            &[base],
            &BTreeMap::from([("craftverse".into(), "*".into())]),
        )
        .unwrap();
    let old = active.lock().clone();
    let original: serde_json::Value = serde_json::from_str(sage.files[0].json).unwrap();
    for key in ["biomes", "dimensions", "weight"] {
        let mut copy = original.clone();
        if key == "weight" {
            copy["biomes"][0]["weight"] = 0.into();
        } else {
            copy[key]
                .as_array_mut()
                .unwrap()
                .push(original[key][0].clone());
        }
        let bad = craftverse_engine::packs::Package {
            files: &[Source {
                json: &copy.to_string(),
                ..sage.files[0]
            }],
            ..sage
        };
        assert!(matches!(
            active.activate(&[base, bad, amber, trail], &roots()),
            Err(LoadError::World(_))
        ));
        assert_eq!(active.lock(), &old);
        assert!(active.catalog().biome("sage:biome:meadow").is_none());
        assert!(active.registry().manifest("sage").is_none());
    }
}
