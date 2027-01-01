//! Pinned, naturally sampled biome witnesses for the native and WASM replay.
use craftverse_engine::{
    coords::Block,
    terrain::{Generator, VERSION, dimensions::Realm},
};
use std::{collections::BTreeSet, fmt::Write};

#[path = "../tests/fixtures/blocks.rs"]
mod blocks;
#[path = "../tests/fixtures/packs/mod.rs"]
mod packs;
#[path = "atlas/save.rs"]
mod save;

#[path = "../tests/fixtures/workshop.rs"]
mod workshop;
fn atlas() -> String {
    let catalog = craftverse_content::catalog();
    let make = |template| {
        Realm::new(
            "sample:save:atlas".to_string().try_into().unwrap(),
            &catalog,
            template,
            Generator::new(42),
        )
        .unwrap()
    };
    let standard = make("craftverse:template:standard");
    let blank = make("craftverse:template:blank");
    let fixtures: Vec<(&str, &str, [i64; 3], &str)> =
        serde_json::from_str(include_str!("../tests/fixtures/atlas.json")).unwrap();
    let mut natural = BTreeSet::new();
    let mut presets = BTreeSet::new();
    let mut variants = BTreeSet::new();
    let mut output = String::new();
    for (instance, id, xyz, variant) in fixtures {
        let dimension = if let Some(d) = standard.get(instance) {
            if variant.is_empty() {
                assert!(natural.insert(id));
            }
            d
        } else {
            assert!(presets.insert(id));
            blank.get(instance).unwrap()
        };
        let s = dimension.sample(Block(xyz)).unwrap();
        let b = s.biome.unwrap();
        assert_eq!(b.id.as_str(), id, "{xyz:?}");
        let spread = if !variant.is_empty() {
            assert!(variants.insert((id, variant)));
            let h = dimension.local_relief(xyz[0], xyz[2]).unwrap();
            assert_eq!(
                variant,
                match h {
                    ..20 => "level",
                    20..55 => "hill",
                    _ => "rugged",
                }
            );
            Some(h)
        } else {
            None
        };
        writeln!(
            output,
            "v{VERSION} 42 {instance} {id} {xyz:?} {variant} {spread:?} {:?} {:?}",
            s.environment, s.material
        )
        .unwrap();
    }
    assert_eq!(natural.len(), 73);
    assert_eq!(presets.len(), 1);
    assert_eq!(variants.len(), 21);
    assert_eq!(
        catalog
            .biomes()
            .map(|b| b.id.as_str())
            .collect::<BTreeSet<_>>(),
        natural.union(&presets).copied().collect()
    );
    save::replay(&catalog, &mut output);
    packs::replay(&mut output);
    blocks::replay(&mut output);
    workshop::replay(&mut output);
    output
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    print!("{}", atlas());
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(target_arch = "wasm32")]
mod wasm {
    static TRACE: std::sync::LazyLock<String> = std::sync::LazyLock::new(super::atlas);
    #[unsafe(no_mangle)]
    pub extern "C" fn trace_ptr() -> *const u8 {
        TRACE.as_ptr()
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn trace_len() -> usize {
        TRACE.len()
    }
}
