use craftverse_engine::{
    coords::Block,
    packs::{Active, Package},
    registry::Source,
    terrain::{
        Generator,
        dimensions::{Habitat, Realm},
    },
};
use std::{collections::BTreeMap, fmt::Write};

macro_rules! fixture {
    ($id:literal) => {
        Package {
            source: concat!("fixture:", $id),
            digest: concat!("test-", $id),
            manifest: include_str!(concat!($id, "/manifest.json")),
            files: &[Source {
                path: "data/worldgen.json",
                json: include_str!(concat!($id, "/data/worldgen.json")),
            }],
        }
    };
}

pub fn library() -> [Package<'static>; 4] {
    [
        craftverse_content::official_package("test-base"),
        fixture!("sage"),
        fixture!("amber"),
        fixture!("trail"),
    ]
}
pub fn roots() -> BTreeMap<String, String> {
    BTreeMap::from([("trail".into(), "*".into()), ("amber".into(), "*".into())])
}

pub fn replay(output: &mut String) {
    let mut active = Active::default();
    let mut lib = library();
    active.activate(&lib, &roots()).unwrap();
    let lock = active.lock().clone();
    let catalog = active.catalog().manifest();
    let forward = sample(&active);
    lib.reverse();
    active.activate(&lib, &roots()).unwrap();
    assert_eq!(&lock, active.lock());
    assert_eq!(catalog, active.catalog().manifest());

    let reverse = sample(&active);
    assert_eq!(forward, reverse);
    output.push_str(&forward);
}

fn sample(active: &Active) -> String {
    let mut output = String::new();
    let realm = Realm::new(
        "demo:save:pack".to_owned().try_into().unwrap(),
        active.catalog(),
        "trail:template:hike",
        Generator::new(42),
    )
    .unwrap();
    let (start, spawn) = realm.start();
    assert_eq!(start.definition().id.as_str(), "sage:dimension:uplands");
    assert_eq!(spawn, Some(Block([-7200, 58, -16000])));
    let Block([x, y, z]) = spawn.unwrap();
    assert!(
        start
            .sample(Block([x, y - 1, z]))
            .unwrap()
            .material
            .is_some()
    );
    for h in [y, y + 1] {
        assert!(start.sample(Block([x, h, z])).unwrap().material.is_none());
    }
    writeln!(
        output,
        "spawn {} {x} {y} {z} {}",
        start.scope().instance.as_str(),
        serde_json::to_string(active.lock()).unwrap()
    )
    .unwrap();

    let home = realm.get("trail:world:home").unwrap();
    let mut counts = [0, 0];
    for x in (-16000..16000).step_by(192) {
        let sample = home.surface(x, z).unwrap();
        if sample.environment.habitat != Habitat::Land {
            continue;
        }
        let id = sample.biome.unwrap().id.as_str();
        let index = match id {
            "sage:biome:meadow" => 0,
            "amber:biome:steppe" => 1,
            _ => panic!("unexpected biome {id}"),
        };
        counts[index] += 1;
        writeln!(
            output,
            "injection {x} {z} {id} {:?}",
            sample.material.unwrap()
        )
        .unwrap();
    }
    assert!(counts.iter().all(|n| *n > 0));
    output
}
