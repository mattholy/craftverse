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

#[test]
fn ocean_transect_crosses_tiles_without_steps() {
    use craftverse_engine::{WorldBounds, terrain::Seabed};
    let g = Generator::new(42);
    let mut ranges = std::collections::BTreeMap::new();
    let mut previous: Option<i64> = None;
    for x in 24000..58000 {
        let c = g.column(x, 0);
        if let Some(kind) = c.seabed {
            assert_eq!(c.water, Some(0));
            assert!(WorldBounds::default().heights().contains(&c.height) && c.height < 0);
            if let Some(last) = previous {
                assert!(last.abs_diff(c.height) <= 4, "x={x}");
            }
            previous = Some(c.height);
            let pair = ranges.entry(kind).or_insert((i64::MAX, 0));
            pair.0 = pair.0.min(-c.height);
            pair.1 = pair.1.max(-c.height);
        } else {
            previous = None;
        }
    }
    println!("seed=42 z=0 x=24000..58000 depths (m) {ranges:?}");
    assert_eq!(ranges.len(), 5);
    assert!(ranges[&Seabed::Ridge].0 < ranges[&Seabed::Basin].0);
    assert!(ranges[&Seabed::Trench].1 > ranges[&Seabed::Basin].1);
}

#[test]
fn both_delta_arms_reach_sea_on_a_continuous_grade() {
    for seed in 42..52 {
        let g = Generator::new(seed);
        let mouth = (24000..30000)
            .find(|&x| g.column(x, -10240).body == Some(WaterBody::Ocean))
            .unwrap()
            - 1;
        assert_eq!(g.column(mouth, -10240).water, None);
        for sign in [-1, 1] {
            let mut last = i64::MAX;
            for d in (-32i64..=5600).rev() {
                let z = -10240 + sign * (1200 - d).max(0) / 4;
                let c = g.column(mouth - d, z);
                assert!(c.height <= last);
                assert_eq!(
                    c.body,
                    Some(if d < 0 {
                        WaterBody::Ocean
                    } else {
                        WaterBody::River
                    })
                );
                if d <= 0 {
                    assert_eq!(c.water, Some(0));
                }
                if last != i64::MAX {
                    assert!(c.water.unwrap() > last);
                }
                last = c.height;
            }
        }
        println!("seed={seed} mouth={mouth} z=-10540/-9940");
    }
}

#[test]
fn wild_delta_crosses_the_inland_shelf_before_reaching_both_sea_outlets() {
    for seed in 42..52 {
        let g = Generator::new(seed).with_wild(true);
        // The outer archipelago fixes the original mouth. Searching for the
        // first ocean cell would mistake a break in the river for an outlet.
        let mouth = 25000 + (g.draw(401, 0, 0) % 4000) as i64;
        assert_eq!(g.column(mouth, -10240).water, None);
        for sign in [-1, 1] {
            let mut last = None;
            for d in (-1i64..=5600).rev() {
                let x = mouth - d;
                let z = -10240 + sign * (1200 - d).max(0) / 4;
                let c = g.column(x, z);
                let expected = if d < 0 {
                    WaterBody::Ocean
                } else {
                    WaterBody::River
                };
                assert_eq!(c.body, Some(expected), "seed={seed} x={x} z={z} d={d}");
                let level = c.water.unwrap();
                if let Some(previous) = last {
                    assert!(level <= previous && previous - level <= 1);
                }
                if d <= 0 {
                    assert_eq!(level, SEA_LEVEL);
                }
                last = Some(level);
            }
        }
    }
}

#[test]
fn sea_temperature_and_wind_preserve_the_coast() {
    use craftverse_engine::terrain::{Scales, Wind};
    let g = Generator::new(42);
    let large = g
        .with_scales(Scales {
            biome_m: 1440,
            ..Scales::default()
        })
        .unwrap();
    let mut zones = std::collections::BTreeSet::new();
    for z in (-32000..32000).step_by(128).chain([-10540, -9940]) {
        for x in (24000..42000).step_by(128).chain([28035, 28036, 28037]) {
            let a = g.column(x, z);
            let b = large.column(x, z);
            assert_eq!(
                (a.height, a.water, a.body, a.seabed, a.shore),
                (b.height, b.water, b.body, b.seabed, b.shore)
            );
            if let Some(m) = a.marine {
                if zones.insert((m.zone, m.deep)) {
                    println!("x={x} z={z} depth={} {m:?}", -a.height);
                }
                if m.deep && m.surface >= 34 {
                    assert!(m.bottom < m.surface);
                }
            }
        }
    }
    assert_eq!(zones.len(), 10);
    for d in [32, 512, 1200, 2400] {
        let x = 28036 - d;
        let a = g.with_wind(Wind::East).column(x, -10240).climate;
        let b = g.column(x, -10240).climate;
        println!(
            "inland={d} onshore={}/{} offshore={}/{}",
            a.temperature, a.moisture, b.temperature, b.moisture
        );
        if d == 32 {
            assert!(a.moisture > b.moisture && a.temperature != b.temperature);
        }
        if d == 2400 {
            assert_eq!(a.temperature, b.temperature);
        }
    }
}

#[test]
fn reversed_sections_match_independent_samples_at_both_mouths_and_shore() {
    use craftverse_engine::{
        coords::{Block, Section},
        registry::{Registry, StableId},
        terrain::Material,
        world::Voxel,
    };
    let g = Generator::new(42);
    let names: Vec<_> = (0..32)
        .map(|n| StableId::try_from(format!("test:block:m{n}")).unwrap())
        .collect();
    let (_, ids) = Registry::default().palette(&names).unwrap();
    let map = |m: Material| Voxel {
        id: ids[m as usize],
        state: None,
        opaque: m != Material::Water,
    };
    for z in [-10540i64, -9940, -10240] {
        let sections: Vec<_> = (1751..=1753)
            .flat_map(|x| (-1..=0).map(move |y| Section([x, y, z.div_euclid(16)])))
            .collect();
        let forward: Vec<_> = sections
            .iter()
            .map(|s| g.section(*s, map).unwrap())
            .collect();
        for (&s, a) in sections.iter().zip(forward).rev() {
            let b = g.section(s, map).unwrap();
            for x in 0..16 {
                for y in 0..16 {
                    for dz in 0..16 {
                        let at = Block([s.0[0] * 16 + x, s.0[1] * 16 + y, s.0[2] * 16 + dz]);
                        let local = at.split().1;
                        assert_eq!(a.get(local), b.get(local));
                        assert_eq!(a.get(local), g.material(at).map(map));
                    }
                }
            }
        }
    }
}

#[test]
fn wild_atoll_has_a_tidal_pass_and_a_distinct_high_caldera() {
    use craftverse_engine::terrain::Shore;
    let g = Generator::new(2027).with_wild(true);
    let centre = g.column(35076, 9633);
    assert_eq!(centre.body, Some(WaterBody::Ocean));
    assert!((-40..0).contains(&centre.height));

    // An ellipse cannot have an open radial pass or unequal opposite radii.
    let mut radii = [0i32; 24];
    let mut beaches = 0;
    for (i, radius) in radii.iter_mut().enumerate() {
        let a = i as f64 * std::f64::consts::TAU / 24.;
        for r in (0..2400).step_by(20) {
            let x = 35076 + (r as f64 * a.cos()) as i64;
            let z = 9633 + (r as f64 * a.sin()) as i64;
            let c = g.column(x, z);
            if c.water.is_none() {
                assert!(!c.island && c.height < 60);
                beaches += usize::from(c.shore == Some(Shore::Beach));
                *radius = r;
            }
        }
    }
    assert!(beaches > 30 && radii.contains(&0));
    assert!(radii.iter().filter(|&&r| r > 0).count() >= 16);
    assert!(
        (0..12).any(|i| radii[i].min(radii[i + 12]) > 0 && (radii[i] - radii[i + 12]).abs() > 300)
    );

    let (x, z) = (-34388, -9966);
    assert_eq!(g.column(x, z).body, Some(WaterBody::Ocean));
    assert!((-1800..1800).step_by(90).any(|u| {
        (-1800..1800)
            .step_by(90)
            .any(|v| g.column(x + u, z + v).height > 260)
    }));
    let other = Generator::new(42).with_wild(true);
    assert!(other.column(34688, 12700).island);
    assert!(!g.column(34688, 12700).island);
}

#[test]
fn wild_bathymetry_joins_across_positive_and_negative_ocean_tiles() {
    use craftverse_engine::{WorldBounds, terrain::Seabed};
    let g = Generator::new(2027).with_wild(true);
    let mut crossed = std::collections::BTreeSet::new();
    for x in 24000..58000 {
        let c = g.column(x, 0);
        if let Some(kind) = c.seabed {
            crossed.insert(kind);
            assert!(WorldBounds::default().heights().contains(&c.height) && c.height < 0);
            let next = g.column(x + 1, 0);
            if next.seabed.is_some() {
                assert!(c.height.abs_diff(next.height) <= 4, "x={x}");
            }
        }
    }
    assert_eq!(
        crossed,
        std::collections::BTreeSet::from([
            Seabed::Shelf,
            Seabed::Slope,
            Seabed::Ridge,
            Seabed::Basin,
            Seabed::Trench
        ])
    );
    for edge in [-40960, 40960] {
        for z in (-32000..32001).step_by(128) {
            let a = g.column(edge - 1, z);
            let b = g.column(edge, z);
            assert_eq!([a.body, b.body], [Some(WaterBody::Ocean); 2]);
            assert!(a.height.abs_diff(b.height) <= 5, "x={edge}, z={z}");
        }
    }
}
