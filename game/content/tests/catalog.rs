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
