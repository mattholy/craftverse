use craftverse_engine::terrain::{Channel, Generator, SEA_LEVEL, WaterBody};

#[test]
fn open_sea_is_distinct_from_closed_basins() {
    let g = Generator::new(42);
    let restored = Generator::restore(&g.manifest().unwrap()).unwrap();
    let [x, z] = g
        .range_plan(0, 0)
        .unwrap()
        .river_point(Channel::Main, 2000)
        .unwrap();
    assert_eq!(g.column(x, z).body, Some(WaterBody::Lake));
    let flat = g.column(-10240, 0);
    assert!(flat.height < SEA_LEVEL && flat.water.is_none());
    for x in (-40000..=40000).step_by(16) {
        let c = g.column(x, 40000);
        assert_eq!(c, restored.column(x, 40000));
        assert_eq!(c.body, Some(WaterBody::Ocean));
        assert_eq!(c.water, Some(0));
        if x.abs() < 20000 {
            assert_ne!(g.column(x, 0).body, Some(WaterBody::Ocean));
        }
    }
}

#[test]
fn island_ring_headland_and_reversed_shores() {
    use craftverse_engine::terrain::{Material, Shore};
    let g = Generator::new(42);
    let sea = |x, z| g.column(x, z).body == Some(WaterBody::Ocean);
    assert!(g.column(35200, 9600).island);
    for d in -2000..=2000 {
        for s in [-2000, 2000] {
            assert!(sea(35200 + d, 9600 + s) && sea(35200 + s, 9600 + d));
        }
    }
    let tip = (20000..36000).find(|&x| sea(x, 4800)).unwrap() - 1;
    assert!((18000..=tip).all(|x| !sea(x, 4800)));
    assert!(sea(tip - 300, 3200) && sea(tip - 300, 6400));
    let mut types = [false; 2];
    for z in (-16000..16000).step_by(512) {
        let edge = (16000..36000).find(|&x| sea(x, z)).unwrap();
        let sample = |x| g.column(x, z);
        let profile: Vec<_> = (edge - 96..edge + 32).map(sample).collect();
        assert!(
            profile
                .iter()
                .rev()
                .copied()
                .eq((edge - 96..edge + 32).rev().map(sample))
        );
        for c in profile {
            if let Some(shore) = c.shore {
                types[shore as usize] = true;
                assert_eq!(
                    c.surface,
                    if shore == Shore::Beach {
                        Material::Sand
                    } else {
                        Material::Rock
                    }
                );
            }
        }
    }
    assert_eq!(types, [true, true]);
}
