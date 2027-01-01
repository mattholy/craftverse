use craftverse_content::catalog;
use craftverse_engine::{
    coords::Block,
    terrain::{
        Generator, Material,
        dimensions::{Catalog, Realm},
    },
};
use serde_json::json;

fn world<'a>(catalog: &'a Catalog, template: &str, seed: u64) -> Realm<'a> {
    Realm::new(
        "test:save:tunnels".to_string().try_into().unwrap(),
        catalog,
        template,
        Generator::new(seed),
    )
    .unwrap()
}

#[test]
fn sealed_boundaries_open_vaults_and_lava_falls_agree_with_point_queries() {
    let catalog = catalog();
    let w = world(&catalog, "craftverse:template:standard", 2027);
    let d = w.get("craftverse:world:nether").unwrap();
    let [min, end] = d.definition().bounds;
    assert_eq!([min, end], [-512, 1536]);
    assert_eq!(d.definition().lava_level, Some(0));
    let mut thickness = [[false; 5]; 2];
    let mut open = false;
    let mut stack = false;
    let mut sea = false;
    // Locate a real vent rather than tying a whole world to one falling column.
    let vent = (-192..192)
        .flat_map(|x| (-192..192).map(move |z| (x, z)))
        .find(|&(x, z)| {
            d.cavern_column(x, z)
                .spans()
                .any(|(lo, hi, m)| m == Material::Lava && hi > 0 && hi - lo > 12)
        })
        .expect("natural fall");
    let mut fall = false;
    for (x, z) in (-4096..4096).step_by(8).map(|x| (x, -16)).chain([
        (i64::MIN, i64::MAX),
        (i64::MAX, i64::MIN),
        vent,
    ]) {
        let c = d.cavern_column(x, z);
        let mut prev = min - 1;
        let mut chambers = 0;
        for (lo, hi, m) in c.spans() {
            assert!(lo > prev && hi >= lo && hi < end);
            if lo > prev + 1 {
                chambers += 1;
                open |= lo - prev > 800;
                assert!(
                    d.sample(Block([x, prev + 1, z]))
                        .unwrap()
                        .material
                        .is_none()
                );
            }
            for y in [lo, hi] {
                let sample = d.sample(Block([x, y, z])).unwrap();
                if sample.mineral.is_some() {
                    assert!(matches!(
                        m,
                        Material::CavernRock
                            | Material::Ash
                            | Material::Basalt
                            | Material::Blackstone
                    ));
                    assert_eq!(sample.material, Some(Material::Ore));
                } else {
                    assert_eq!(sample.material, Some(m));
                }
            }
            if m == Material::Lava {
                sea |= hi == 0 && lo < 0;
                if hi > 0 {
                    fall = true;
                    assert!(c.material(hi + 1).is_some());
                    assert_eq!(lo, c.floor + 1);
                }
            }
            if m == Material::Bedrock {
                assert!(lo == min || hi == end - 1);
                thickness[usize::from(lo != min)][(hi - lo) as usize] = true;
            }
            prev = hi;
        }
        stack |= chambers >= 4;
        for y in [min, end - 1] {
            assert_eq!(c.material(y), Some(Material::Bedrock));
        }
        for y in [min - 1, end] {
            assert!(d.sample(Block([x, y, z])).is_none());
        }
        if c.floor < 0 {
            assert_eq!(c.material(0), Some(Material::Lava));
        }
    }
    assert!(
        open && stack && sea && fall,
        "open={open} stack={stack} sea={sea} fall={fall}"
    );
    assert_eq!(thickness, [[true; 5]; 2]);
}

#[test]
fn cavern_recipes_scale_and_translate_without_official_content() {
    let mut pack = json!({
        "version":1,
        "dimensions":[{"id":"reef:dimension:deep","algorithm":"Cavern","bounds":[-100,384],"lava_level":0}],
        "biomes":[{"id":"reef:biome:rock","habitat":"Cavern","weight":1,"targets":["reef:dimension:deep"]}],
        "templates":[{"id":"reef:template:world","start":"reef:world:trench","instances":[
            {"id":"reef:world:trench","dimension":"reef:dimension:deep","salt":8}
        ]}]
    });
    let load = |pack: &serde_json::Value| Catalog::freeze([("reef", pack.to_string().as_str())]);
    let defaults = load(&pack).unwrap();
    let params = &mut pack["dimensions"][0];
    params["bounds"] = json!([100, 584]);
    params["lava_level"] = json!(200);
    params["vaults"] = json!({"scale":96,"tiers":1,"crust":5});
    let shifted = load(&pack).unwrap();
    let a = world(&defaults, "reef:template:world", 73);
    let b = world(&shifted, "reef:template:world", 73);
    let records = |w: &Realm<'_>, offset: i64| {
        (0..128)
            .flat_map(|i| {
                let col = w.start().0.cavern_column(i * 31, -i * 7);
                col.spans()
                    .map(|(lo, hi, m)| (lo - offset, hi - offset, m))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(records(&a, 0), records(&b, 200));
    pack["dimensions"][0]["vaults"] = json!({"scale":64,"tiers":8,"crust":16});
    let tight = load(&pack).unwrap();
    let c = world(&tight, "reef:template:world", 73);
    assert_ne!(records(&a, 0), records(&c, 200));
    assert_ne!(
        records(&a, 0),
        records(&world(&defaults, "reef:template:world", 74), 0)
    );
    for (key, value) in [
        ("scale", 63),
        ("scale", 2049),
        ("tiers", 0),
        ("tiers", 9),
        ("crust", 0),
        ("crust", 17),
        ("unknown", 1),
    ] {
        let mut bad = pack.clone();
        bad["dimensions"][0]["vaults"][key] = json!(value);
        assert!(load(&bad).is_err(), "{key}={value}");
    }
    pack["dimensions"][0]["bounds"] = json!([100, 583]);
    assert!(load(&pack).is_err());
}

#[test]
fn climate_partitions_and_substrates_survive_seeds_and_vertical_sampling() {
    use Material::*;
    let catalog = catalog();
    assert_eq!(catalog.relief_version(), 4);
    let mut maps = vec![];
    for seed in [42, 2027, 18733] {
        let w = world(&catalog, "craftverse:template:standard", seed);
        let d = w.get("craftverse:world:nether").unwrap();
        let mut map = Vec::new();
        let mut air = 0;
        let mut columns = 0;
        let mut marker = [false; 8];
        for x in (-1792..1792).step_by(27) {
            for z in (-1792..1792).step_by(29) {
                let col = d.cavern_column(x, z);
                let y = col.floor;
                let s = d.cavern_at(Block([x, y, z]), &col);
                let rule = s.biome.unwrap();
                let e = s.environment;
                let distance = |p: [i32; 3]| {
                    (p[0] - e.temperature).pow(2) + (p[1] - e.moisture).pow(2) + p[2].pow(2)
                };
                let best = d
                    .definition()
                    .biomes
                    .iter()
                    .map(|id| distance(catalog.biome(id.as_str()).unwrap().cavern.unwrap().climate))
                    .min()
                    .unwrap();
                assert_eq!(distance(rule.cavern.unwrap().climate), best);
                map.push(rule.id.name());
                if y < 0 {
                    assert!(!matches!(s.material, Some(EmberSoil | BlueSoil)));
                }
                let h = y.max(0);
                columns += 1;
                if col.material(h + 1).is_none()
                    && col
                        .spans()
                        .find(|s| s.0 > h)
                        .is_some_and(|s| (12..=112).contains(&(s.0 - h)))
                {
                    air += 1;
                }
                for (lo, hi, m) in col.spans() {
                    match (rule.id.name(), m) {
                        ("basalt_deltas", Blackstone) => marker[0] = true,
                        ("basalt_deltas", Magma) => marker[1] = true,
                        ("crimson_forest", EmberSoil) if hi == y => marker[2] = true,
                        ("warped_forest", BlueSoil) if hi == y => marker[3] = true,
                        ("nether_wastes", Gravel) => marker[4] = true,
                        ("soul_sand_valley", SoulSoil) => marker[5] = true,
                        ("soul_sand_valley", SoulClay) => marker[6] = true,
                        ("soul_sand_valley", Basalt)
                            if lo == y + 1 && hi > lo + 3 && col.material(hi + 1).is_some() =>
                        {
                            marker[7] = true
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(air > columns / 3, "seed={seed} {air}/{columns}");
        assert!(marker.into_iter().all(|v| v), "seed={seed} {marker:?}");
        maps.push(map);
    }
    assert!(maps.windows(2).all(|pair| pair[0] != pair[1]));
}

#[test]
fn cavern_climate_rejects_foreign_habitat_and_unsafe_layers() {
    let mut pack = json!({
        "version":1,
        "dimensions":[{"id":"reef:dimension:crater","algorithm":"Cavern","bounds":[-100,384],"lava_level":0}],
        "biomes":[{"id":"reef:biome:rock","habitat":"Cavern","weight":1,"targets":["reef:dimension:crater"],
            "surface":"Basalt","cavern":{"climate":[100,400,10],"form":"Columns","patch":"Blackstone"}}]
    });
    let load = |pack: &serde_json::Value| Catalog::freeze([("reef", pack.to_string().as_str())]);
    assert!(load(&pack).is_ok());
    for (key, value) in [
        ("climate", json!([1001, 0, 0])),
        ("climate", json!([0, -1001, 0])),
        ("climate", json!([0, 0, -1])),
        ("form", json!("no_form")),
        ("patch", json!("Bedrock")),
        ("shore", json!("Lava")),
    ] {
        let mut bad = pack.clone();
        bad["biomes"][0]["cavern"][key] = value;
        assert!(load(&bad).is_err());
    }
    pack["biomes"][0]["habitat"] = json!("Land");
    assert!(load(&pack).is_err());
}
