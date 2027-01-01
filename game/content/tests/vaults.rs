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
    let mut fall = false;
    for (x, z) in (-4096..4096).step_by(8).map(|x| (x, -16)).chain([
        (i64::MIN, i64::MAX),
        (i64::MAX, i64::MIN),
        (-1960, -1912),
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
                assert_eq!(d.sample(Block([x, y, z])).unwrap().material, Some(m));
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
    assert!(open && stack && sea && fall);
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
