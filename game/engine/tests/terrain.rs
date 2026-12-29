use craftverse_engine::{
    coords::{Block, Section},
    registry::{Registry, StableId},
    terrain::{Generator, Material},
    world::Voxel,
};

#[test]
fn section_samples_match_world_layers_on_both_sides_of_seams() {
    let g = Generator::new(42);
    let registry = Registry::default();
    let names: Vec<_> = (0..32)
        .map(|i| StableId::try_from(format!("terrain:m{i}")).unwrap())
        .collect();
    let (_, ids) = registry.palette(&names).unwrap();
    let map = |m: Material| Voxel {
        id: ids[m as usize],
        state: None,
        opaque: true,
    };
    let y = g.column(0, 0).height;
    for sx in [-1, 0] {
        for sy in y.div_euclid(16) - 1..=y.div_euclid(16) + 1 {
            let section = Section([sx, sy, 0]);
            let data = g.section(section, map).unwrap();
            for x in sx * 16..sx * 16 + 16 {
                for z in 0..16 {
                    let col = g.column(x, z);
                    assert_eq!(col, Generator::new(42).column(x, z));
                    assert!((col.height - g.column(x + 1, z).height).abs() <= 1);
                    for h in sy * 16..sy * 16 + 16 {
                        let block = Block([x, h, z]);
                        assert_eq!(data.get(block.split().1), g.material(block).map(map));
                    }
                }
            }
        }
    }
    assert_eq!(g.material(Block([0, y, 0])), Some(g.column(0, 0).surface));
    assert_eq!(g.material(Block([0, y - 1, 0])), Some(Material::Soil));
    assert_eq!(g.material(Block([0, y - 4, 0])), Some(Material::Rock));
    assert_eq!(g.material(Block([0, y + 1, 0])), None);
}

#[test]
fn climate_sample_contains_dry_grassland_forest_and_ecotones() {
    use craftverse_engine::terrain::Biome;
    let g = Generator::new(42);
    let mut found = std::collections::BTreeSet::new();
    for z in (-4096..4096).step_by(64) {
        for x in (-4096..4096).step_by(64) {
            let climate = g.column(x, z).climate;
            assert!((0..=1000).contains(&climate.moisture));
            found.insert(climate.biome);
        }
    }
    for biome in [
        Biome::Steppe,
        Biome::Meadow,
        Biome::Forest,
        Biome::Transition,
    ] {
        assert!(found.contains(&biome));
    }
}

#[test]
fn cave_crossings_and_ore_density_are_measured_in_host_rock() {
    use craftverse_engine::terrain::OreBand;
    let band = OreBand {
        min_y: -80,
        max_y: -49,
        per_thousand: 24,
    };
    let g = Generator::new(42).with_ore(band).unwrap();
    let (mut ore, mut host, mut crossings) = (0, 0, 0);
    for z in -32..32 {
        for y in -81..=-48 {
            if (-2..=1).all(|x| g.material(Block([x, y, z])).is_none()) {
                crossings += 1;
            }
            for x in -16..16 {
                let material = g.material(Block([x, y, z]));
                if (band.min_y..=band.max_y).contains(&y) {
                    host += usize::from(material.is_some());
                    ore += usize::from(material == Some(Material::Ore));
                } else {
                    assert_ne!(material, Some(Material::Ore));
                }
            }
        }
    }
    let density = 1000.0 * ore as f64 / host as f64;
    println!("cave crossings={crossings}, ore={ore}/{host} ({density:.2} per thousand)");
    assert!((20.0..=28.0).contains(&density));
    assert!(crossings > 0);
    assert!(
        g.with_ore(OreBand {
            per_thousand: 1001,
            ..band
        })
        .is_none()
    );
}
