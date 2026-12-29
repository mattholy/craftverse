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
