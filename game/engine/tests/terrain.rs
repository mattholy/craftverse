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
