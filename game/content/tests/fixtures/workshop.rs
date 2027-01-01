//! The package library here consists solely of test fixtures and official package.
use super::blocks::{SALT, coast};
use craftverse_content::official_package;
use craftverse_engine::{
    inventory::Slot,
    packs::{Active, Package},
    registry::Source,
};
use std::{collections::BTreeMap, fmt::Write};

pub const PRESS: Source = Source {
    path: "data/workshop.json",
    json: include_str!("../../../../tests/fixtures/packs/salt-brick/data/workshop.json"),
};
pub const ADDON: Package = Package {
    manifest: include_str!("../../../../tests/fixtures/packs/coast-addon/manifest.json"),
    source: "file:shore",
    digest: "fixture-shore",
    files: &[Source {
        path: "data/workshop.json",
        json: include_str!("../../../../tests/fixtures/packs/coast-addon/data/workshop.json"),
    }],
};
pub fn roots(id: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(id.into(), "*".into())])
}
pub fn stack(id: &str, count: u16) -> Slot {
    Some(craftverse_engine::inventory::Stack {
        item: id.to_owned().try_into().unwrap(),
        count: count.try_into().unwrap(),
        durability: None,
    })
}
pub fn replay(output: &mut String) {
    let external = coast(&[SALT, PRESS]);
    let base = official_package("fixture-base");
    let mut alone = Active::default();
    alone.activate(&[external], &roots("coast")).unwrap();
    let mut both = Active::default();
    both.activate(&[ADDON, external, base], &roots("shore"))
        .unwrap();
    let solo = alone.workshop();
    let combined = both.workshop();
    assert!(solo.station("craftverse:station:furnace").is_none());
    assert!(combined.station("craftverse:station:furnace").is_some());
    let brick = solo.item("coast:item:salt_brick").unwrap();
    let block = &brick.places.as_ref().unwrap().id;
    assert_eq!(block.as_str(), "coast:block:salt_brick");
    assert!(solo.item(block.as_str()).is_none());
    assert!(alone.registry().block(brick.id.as_str()).is_none());
    let mut cross = [
        stack("craftverse:item:dirt", 1),
        None,
        None,
        stack("craftverse:item:sand", 1),
    ];
    let mut bag = [None];
    assert!(!solo.craft(&mut cross, &mut bag));
    assert!(combined.craft(&mut cross, &mut bag));
    assert_eq!(bag, [stack("coast:item:salt_brick", 1)]);
    assert!(cross.iter().all(Option::is_none));
    let mut grid = [stack("coast:item:salt", 4), None, None, None];
    let before = grid.clone();
    let mut bag = [
        stack("coast:item:salt_brick", 3),
        stack("coast:item:wrap", 2),
    ];
    assert!(!solo.craft(&mut grid, &mut bag));
    assert_eq!(grid, before);
    assert_eq!(bag[0], stack("coast:item:salt_brick", 3));
    bag[1] = stack("coast:item:wrap", 1);
    assert!(solo.craft(&mut grid, &mut bag));
    assert_eq!(
        bag,
        [
            stack("coast:item:salt_brick", 4),
            stack("coast:item:wrap", 2)
        ]
    );
    let start = solo.start("coast:start:starter").unwrap();
    assert_eq!(start.capacity.get(), 6);
    let id = start.station.as_str();
    let press = solo.processor(id).unwrap();
    let mut a = solo.station(id).unwrap().create();
    a.slots[0] = Some(start.items[0].clone());
    assert!(!press.step(&mut a)); // Item limit 8, machine limit 6.
    a.slots[0] = stack("coast:item:salt", 6);
    assert!(press.step(&mut a));
    let mut b = a.clone();
    b.slots[0] = stack("craftverse:item:sand", 2);
    let other = combined.processor(id).unwrap();
    other.changed(&a, &mut b);
    assert_eq!(b.elapsed, 0);
    assert!(!press.step(&mut b));
    for _ in 0..5 {
        assert!(other.step(&mut b));
    }
    assert_eq!(b.output, stack("coast:item:salt_brick", 1));
    let mut restored = Active::default();
    restored.restore(&[base, external], alone.lock()).unwrap();
    let mut saved = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    let restarted = restored.workshop().processor(id).unwrap();
    for _ in 0..5 {
        assert!(restarted.step(&mut saved));
    }
    assert_eq!(saved.output, stack("coast:item:salt_brick", 2));
    assert!(restarted.full(&saved));
    assert!(!restarted.step(&mut saved));
    assert_eq!(saved.slots, [stack("coast:item:salt", 2)]);
    writeln!(
        output,
        "workshop {} {}",
        serde_json::to_string(&bag).unwrap(),
        serde_json::to_string(&saved).unwrap()
    )
    .unwrap();
}
