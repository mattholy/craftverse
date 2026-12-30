use craftverse_engine::{
    registry::StableId,
    save::{Error, LegacyHome, Manifest},
    terrain::Generator,
};

fn id(s: &str) -> StableId {
    s.to_owned().try_into().unwrap()
}
fn home() -> LegacyHome {
    LegacyHome {
        template: id("craftverse:standard"),
        instance: id("craftverse:home"),
    }
}
const LEGACY: &[u8] = include_bytes!("fixtures/save-v1.json");

#[test]
fn single_dimension_fixture_retains_recipe_slots_and_full_width_clock() {
    let m = Manifest::read(LEGACY, home()).unwrap();
    assert_eq!(m.world, id("test:old"));
    assert_eq!(m.generator(), Ok(Generator::new(42)));
    assert_eq!(m.revision, 7);
    assert_eq!(m.dimensions[0].tick, (1 << 53) + 1);
    assert_eq!(m.dimensions[0].palette, [id("test:rock"), id("test:glass")]);
    assert_eq!(m.extensions[0].version, "1.2.0");
    let new = Manifest::new(
        m.world,
        u64::MAX,
        m.template,
        Generator::new(u64::MAX),
        m.extensions,
        m.dimensions,
    )
    .unwrap();
    assert_eq!(Manifest::read(&new.encode().unwrap(), home()).unwrap(), new);
    assert_eq!(new.generator(), Ok(Generator::new(u64::MAX)));
}

#[test]
fn refuse_ambiguous_content_or_recipes() {
    let mut m = Manifest::read(LEGACY, home()).unwrap();
    m.dimensions[0].palette.push(id("test:glass"));
    assert_eq!(m.encode(), Err(Error::Invalid));
    m.dimensions[0].palette.pop();
    m.extensions.push(m.extensions[0].clone());
    assert_eq!(m.encode(), Err(Error::Invalid));
    let mut data: serde_json::Value = serde_json::from_slice(LEGACY).unwrap();
    data["generator"]["version"] = 11.into();
    assert!(matches!(
        Manifest::read(data.to_string().as_bytes(), home()),
        Err(Error::Generator(_))
    ));
}
