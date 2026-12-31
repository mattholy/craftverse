use craftverse_content::OFFICIAL;
use craftverse_engine::terrain::dimensions::Catalog;

const EXTRA: &str = r#"{"version":1,"requires":["craftverse"],
"dimensions":[{"id":"test:fourth","algorithm":"Terrain","bounds":[-1024,3072],"biomes":["test:prairie"]}],
"biomes":[{"id":"test:prairie","habitat":"Any","weight":7,"targets":["craftverse:surface"]}]}"#;

#[test]
fn package_order_does_not_change_the_mapping() {
    let a = Catalog::freeze([OFFICIAL, ("test", EXTRA)]).unwrap();
    let b = Catalog::freeze([("test", EXTRA), OFFICIAL]).unwrap();
    assert_eq!(a.manifest(), b.manifest());
    for id in ["test:fourth", "craftverse:surface"] {
        assert!(a.dimension(id).unwrap().biomes.contains("test:prairie"));
    }
    for invalid in [
        EXTRA.replace(":7", ":0"),
        EXTRA.replace("test:prairie", "other:bad"),
        EXTRA.replace("craftverse:surface", "test:missing"),
        EXTRA.replace("\"craftverse\"", "\"test\""),
        EXTRA.replace("test:fourth", "bad"),
    ] {
        assert!(Catalog::freeze([OFFICIAL, ("test", &invalid)]).is_err());
    }
    assert!(Catalog::freeze([OFFICIAL, OFFICIAL]).is_err());
}

#[test]
fn same_coordinates_in_four_scopes_do_not_share_edits_or_generation() {
    use craftverse_engine::{
        coords::{Block, Section},
        registry::{Registry, StableId},
        terrain::{Generator, RestoreError, dimensions::Realm},
        world::{ChunkPos, Phase, Voxel},
    };
    let pack = r#"{"version":1,"templates":[{"id":"test:twin","start":"test:a","instances":[
    {"id":"test:a","dimension":"craftverse:surface","salt":0},
    {"id":"test:b","dimension":"craftverse:surface","salt":7}]}]}"#;
    let catalog = Catalog::freeze([OFFICIAL, ("test", pack)]).unwrap();
    let make = |id: &str| {
        Realm::new(
            StableId::try_from(id.to_string()).unwrap(),
            &catalog,
            "test:twin",
            Generator::new(42),
        )
        .unwrap()
    };
    let mut worlds = [make("save:first"), make("save:second")];
    let (_, ids) = Registry::default()
        .palette(&[StableId::try_from("test:stone".to_string()).unwrap()])
        .unwrap();
    let voxel = Voxel {
        id: ids[0],
        state: None,
        opaque: true,
    };
    let pos = ChunkPos(0, 0);
    // Both independently salted worlds must have solid ground at the edit.
    let at = (0..16)
        .flat_map(|y| (0..16).flat_map(move |x| (0..16).map(move |z| Block([x, y, z]))))
        .find(|&at| {
            ["test:a", "test:b"].into_iter().all(|id| {
                worlds[0]
                    .get(id)
                    .unwrap()
                    .sample(at)
                    .unwrap()
                    .material
                    .is_some()
            })
        })
        .unwrap();
    let generate = |d: &mut craftverse_engine::terrain::dimensions::Dimension<'_>| {
        let section = d.section(Section([0, 0, 0]), |_| voxel).unwrap();
        let w = d.storage();
        let generation = w.request(pos).unwrap();
        w.begin_generation(&generation).unwrap();
        w.load_sections(&generation, 0, [(0, section)]).unwrap();
    };
    let mut keys = std::collections::BTreeSet::new();
    for realm in &mut worlds {
        for id in ["test:a", "test:b"] {
            let d = realm.get_mut(id).unwrap();
            assert!(keys.insert(d.scope().clone()));
            generate(d);
            assert_eq!(d.storage().get(at), Ok(Some(voxel)));
        }
    }
    let d = worlds[0].get_mut("test:a").unwrap();
    let recipe = d.recipe();
    d.verify(&recipe).unwrap();
    let mut old: serde_json::Value = serde_json::from_str(&recipe).unwrap();
    old["generator"]["version"] = 6.into();
    assert!(matches!(
        d.verify(&old.to_string()),
        Err(RestoreError::MigrationRequired { saved: 6, .. })
    ));
    d.storage().set(at, None).unwrap();
    for (n, realm) in worlds.iter_mut().enumerate() {
        for id in ["test:a", "test:b"] {
            if n == 0 && id == "test:a" {
                continue;
            }
            let d = realm.get_mut(id).unwrap();
            assert!(d.verify(&recipe).is_err());
            let w = d.storage();
            assert_eq!(w.get(at), Ok(Some(voxel)));
            w.unload(pos).unwrap();
            assert_eq!(w.phase(pos), Phase::Unloaded);
            generate(d);
            assert_eq!(d.storage().get(at), Ok(Some(voxel)));
            assert_eq!(d.storage().revision(pos), Some(0));
        }
    }
    assert_eq!(
        worlds[0].get_mut("test:a").unwrap().storage().get(at),
        Ok(None)
    );
}

#[test]
fn external_rules_generate_in_their_own_dimension_and_leave_other_types_alone() {
    use craftverse_engine::terrain::{Generator, dimensions::Realm};
    let pack = r#"{"version":2,"requires":["craftverse"],
    "dimensions":[{"id":"test:fourth","algorithm":"Terrain","bounds":[-1024,3072]}],
    "biomes":[{"id":"test:amber","habitat":"Any","weight":1,"surface":"Clay","targets":["test:fourth"]},
    {"id":"test:wheat","habitat":"Any","weight":3,"surface":"Grass","targets":["test:fourth"]}],
    "templates":[{"id":"test:extra","start":"test:start","instances":[
    {"id":"test:start","dimension":"test:fourth","salt":5}]}]}"#;
    let mut reversed: serde_json::Value = serde_json::from_str(pack).unwrap();
    reversed["biomes"].as_array_mut().unwrap().reverse();
    let a = Catalog::freeze([("test", pack), OFFICIAL]).unwrap();
    let b = Catalog::freeze([OFFICIAL, ("test", &reversed.to_string())]).unwrap();
    let sample = |catalog: &Catalog, template: &str, instance: &str| {
        let w = Realm::new(
            "test:save".to_string().try_into().unwrap(),
            catalog,
            template,
            Generator::new(42),
        )
        .unwrap();
        let d = w.get(instance).unwrap();
        (0..128)
            .map(|i| {
                let s = d.surface(i * 96, 0).unwrap();
                (s.biome.unwrap().id.clone(), s.material, s.at)
            })
            .collect::<Vec<_>>()
    };
    let extra = sample(&a, "test:extra", "test:start");
    assert_eq!(extra, sample(&b, "test:extra", "test:start"));
    let wheat = extra
        .iter()
        .filter(|v| v.0.as_str() == "test:wheat")
        .count();
    assert!(wheat > 64 && wheat < 128);
    assert_eq!(
        sample(&a, "craftverse:standard", "craftverse:home"),
        sample(
            &craftverse_content::catalog(),
            "craftverse:standard",
            "craftverse:home"
        )
    );
}
