use craftverse_content::OFFICIAL;
use craftverse_engine::terrain::dimensions::Catalog;

const EXTRA: &str = r#"{"version":1,"requires":["craftverse"],
"dimensions":[{"id":"test:dimension:fourth","algorithm":"Terrain","bounds":[-1024,3072],"biomes":["test:biome:prairie"]}],
"biomes":[{"id":"test:biome:prairie","habitat":"Any","weight":7,"targets":["craftverse:dimension:surface"]}]}"#;

#[test]
fn package_order_does_not_change_the_mapping() {
    let a = Catalog::freeze([OFFICIAL, ("test", EXTRA)]).unwrap();
    let b = Catalog::freeze([("test", EXTRA), OFFICIAL]).unwrap();
    assert_eq!(a.manifest(), b.manifest());
    for id in ["test:dimension:fourth", "craftverse:dimension:surface"] {
        assert!(
            a.dimension(id)
                .unwrap()
                .biomes
                .contains("test:biome:prairie")
        );
    }
    for invalid in [
        EXTRA.replace(":7", ":0"),
        EXTRA.replace("test:biome:prairie", "other:biome:bad"),
        EXTRA.replace("craftverse:dimension:surface", "test:dimension:missing"),
        EXTRA.replace("\"craftverse\"", "\"test\""),
        EXTRA.replace("test:dimension:fourth", "bad"),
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
    let pack = r#"{"version":1,"templates":[{"id":"test:template:twin","start":"test:world:a","instances":[
    {"id":"test:world:a","dimension":"craftverse:dimension:surface","salt":0},
    {"id":"test:world:b","dimension":"craftverse:dimension:surface","salt":7}]}]}"#;
    let catalog = Catalog::freeze([OFFICIAL, ("test", pack)]).unwrap();
    let make = |id: &str| {
        Realm::new(
            StableId::try_from(id.to_string()).unwrap(),
            &catalog,
            "test:template:twin",
            Generator::new(42),
        )
        .unwrap()
    };
    let mut worlds = [make("test:save:first"), make("test:save:second")];
    let (_, ids) = Registry::default()
        .palette(&[StableId::try_from("test:block:stone".to_string()).unwrap()])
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
            ["test:world:a", "test:world:b"].into_iter().all(|id| {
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
        for id in ["test:world:a", "test:world:b"] {
            let d = realm.get_mut(id).unwrap();
            assert!(keys.insert(d.scope().clone()));
            generate(d);
            assert_eq!(d.storage().get(at), Ok(Some(voxel)));
        }
    }
    let d = worlds[0].get_mut("test:world:a").unwrap();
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
        for id in ["test:world:a", "test:world:b"] {
            if n == 0 && id == "test:world:a" {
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
        worlds[0].get_mut("test:world:a").unwrap().storage().get(at),
        Ok(None)
    );
}

#[test]
fn external_rules_generate_in_their_own_dimension_and_leave_other_types_alone() {
    use craftverse_engine::terrain::{Generator, dimensions::Realm};
    let pack = r#"{"version":2,"requires":["craftverse"],
    "dimensions":[{"id":"test:dimension:fourth","algorithm":"Terrain","bounds":[-1024,3072]}],
    "biomes":[{"id":"test:biome:amber","habitat":"Any","weight":1,"surface":"Clay","targets":["test:dimension:fourth"]},
    {"id":"test:biome:wheat","habitat":"Any","weight":3,"surface":"Grass","targets":["test:dimension:fourth"]}],
    "templates":[{"id":"test:template:extra","start":"test:world:start","instances":[
    {"id":"test:world:start","dimension":"test:dimension:fourth","salt":5}]}]}"#;
    let mut reversed: serde_json::Value = serde_json::from_str(pack).unwrap();
    reversed["biomes"].as_array_mut().unwrap().reverse();
    let a = Catalog::freeze([("test", pack), OFFICIAL]).unwrap();
    let b = Catalog::freeze([OFFICIAL, ("test", &reversed.to_string())]).unwrap();
    let sample = |catalog: &Catalog, template: &str, instance: &str| {
        let w = Realm::new(
            "test:save:save".to_string().try_into().unwrap(),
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
    let extra = sample(&a, "test:template:extra", "test:world:start");
    assert_eq!(extra, sample(&b, "test:template:extra", "test:world:start"));
    let wheat = extra
        .iter()
        .filter(|v| v.0.as_str() == "test:biome:wheat")
        .count();
    assert!(wheat > 64 && wheat < 128);
    assert_eq!(
        sample(
            &a,
            "craftverse:template:standard",
            "craftverse:world:overworld"
        ),
        sample(
            &craftverse_content::catalog(),
            "craftverse:template:standard",
            "craftverse:world:overworld"
        )
    );
}

#[test]
fn imported_world_keeps_the_provider_identity_and_rejects_spoofed_or_repeated_ids() {
    let provider = include_str!("../../../tests/fixtures/packs/aerie/data/worldgen.json");
    let host = r#"{"version":1,"requires":["aerie"],"templates":[{"id":"demo:template:main","start":"aerie:world:reef","imports":["aerie:world:reef"]}]}"#;
    let resolve = |a: &str, b: &str| Catalog::freeze([("demo", a), ("aerie", b)]);
    let catalog = resolve(host, provider).unwrap();
    let t = catalog.template("demo:template:main").unwrap();
    assert_eq!(t.instances.len(), 1);
    assert_eq!(t.instances[0].id.as_str(), "aerie:world:reef");
    assert_eq!(t.instances[0].dimension.as_str(), "aerie:dimension:drift");
    for bad in [
        provider.replace("aerie:world:reef", "demo:world:reef"),
        provider.replace("aerie:world:reef", "aerie:particle:reef"),
        provider.replace("aerie:dimension:drift", "aerie:world:drift"),
        provider.replace("aerie:biome:reef", "aerie:world:reef"),
    ] {
        assert!(resolve(host, &bad).is_err());
    }
    for bad in [
        host.replace("world:reef", "world:lost"),
        host.replace("world:reef", "item:reef"),
        host.replace(
            "[\"aerie:world:reef\"]",
            "[\"aerie:world:reef\",\"aerie:world:reef\"]",
        ),
    ] {
        assert!(resolve(&bad, provider).is_err());
    }
}
