use craftverse_content::catalog;
use craftverse_engine::{
    coords::Block,
    terrain::{
        Generator, Material,
        dimensions::{Catalog, Habitat, Realm},
    },
};
fn world(c: &Catalog) -> Realm<'_> {
    Realm::new(
        "save:one".to_string().try_into().unwrap(),
        c,
        "craftverse:standard",
        Generator::new(42),
    )
    .unwrap()
}
#[test]
fn vertical_habitats_and_surface_agree() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:home").unwrap();
    let floor = d.surface(36000, 0).unwrap();
    assert_eq!(floor.environment.habitat, Habitat::Seafloor);
    let fine = d.sample(floor.at).unwrap();
    assert_eq!(fine.material, floor.material);
    assert_eq!(fine.biome.unwrap().id, floor.biome.unwrap().id);
    for y in floor.at.0[1] + 1..=0 {
        let water = d.sample(Block([36000, y, 0])).unwrap();
        assert_eq!(water.environment.habitat, Habitat::Ocean);
        assert_eq!(water.material, Some(Material::Water));
        assert_ne!(water.biome.unwrap().id, floor.biome.unwrap().id);
    }
    let cave = (-1024..floor.at.0[1])
        .map(|y| d.sample(Block([36000, y, 0])).unwrap())
        .find(|s| s.environment.habitat == Habitat::Cave)
        .unwrap();
    assert!(cave.material.is_none() && cave.biome.is_some());
    println!("column x=36000 floor={:?} cave={:?}", floor.at, cave.at);
}

#[test]
fn adjacent_vertical_sections_match_single_cells() {
    use craftverse_engine::{
        coords::Section,
        registry::{Registry, StableId},
        world::Voxel,
    };
    let names: Vec<_> = (0..64)
        .map(|i| StableId::try_from(format!("test:m{i}")).unwrap())
        .collect();
    let (_, ids) = Registry::default().palette(&names).unwrap();
    let map = |m: Material| Voxel {
        id: ids[m as usize],
        state: None,
        opaque: m != Material::Water,
    };
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:home").unwrap();
    for sy in [-39, -40, -41, -42] {
        let section = Section([2250, sy, 0]);
        let data = d.section(section, map).unwrap();
        for y in sy * 16..sy * 16 + 16 {
            for x in 36000..36016 {
                let at = Block([x, y, 0]);
                assert_eq!(
                    data.get(at.split().1),
                    d.sample(at).unwrap().material.map(map)
                );
            }
        }
    }
}

#[test]
fn temperate_cold_and_mountains() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:home").unwrap();
    let mut missing = std::collections::BTreeSet::from([
        "grassland",
        "sunfield",
        "silverwood",
        "tall_silverwood",
        "rose_grove",
        "blossom",
        "woodland",
        "shade",
        "lightwell",
        "ghostwood",
        "snowplain",
        "ice_spires",
        "frostpine",
        "needlewood",
        "elder_pine",
        "elder_fir",
        "wind_stone",
        "wind_gravel",
        "wind_forest",
        "upland",
        "cloudgrove",
        "scree",
        "snow_slope",
        "ice_crown",
        "sawtooth",
    ]);
    for z in (-16000..16000).step_by(160) {
        for x in (-16000..16000).step_by(160) {
            let s = d.surface(x, z).unwrap();
            if let Some(b) = s.biome {
                let id = b.id.as_str().split_once(':').unwrap().1;
                if missing.remove(id) {
                    assert_eq!(s.material, b.surface);
                    assert_eq!(d.sample(s.at).unwrap().biome.unwrap().id, b.id);
                    println!("{} {:?} {:?}", id, s.at, s.material);
                    if missing.is_empty() {
                        return;
                    }
                }
            }
        }
    }
    panic!("missing {missing:?}");
}

#[test]
fn registered_surfaces_keep_the_ascent() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:home").unwrap();
    let mut last = 31;
    for x in (5371..=8271).rev() {
        let y = d.surface(x, 5031).unwrap().at.0[1];
        assert!(y.abs_diff(last) <= 1);
        last = y;
    }
    assert_eq!(last, 1755);
}
