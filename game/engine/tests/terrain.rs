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
        .map(|i| StableId::try_from(format!("terrain:block:m{i}")).unwrap())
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

#[test]
fn four_chunk_structure_has_one_owner_and_order_independent_fragments() {
    use craftverse_engine::world::ChunkPos;
    let g = Generator::new(42);
    let owner = (-32..32)
        .flat_map(|x| (-32..32).map(move |z| ChunkPos(x, z)))
        .find_map(|p| {
            g.ruins(p).into_iter().find(|r| {
                r.owner() == p
                    && [0, 2]
                        .iter()
                        .all(|&axis| r.center().0[axis].rem_euclid(16) < 3)
            })
        })
        .unwrap();
    let ChunkPos(x, z) = owner.owner();
    let mut chunks = [
        ChunkPos(x, z),
        ChunkPos(x - 1, z),
        ChunkPos(x, z - 1),
        ChunkPos(x - 1, z - 1),
    ];
    let layout=serde_json::from_str(r#"{"id":"test:structure:ruin","parts":[[[-3,0,-3],[7,1,7],"test:block:stone"],[[-3,1,-3],[1,4,1],"test:block:stone"],[[3,1,-3],[1,4,1],"test:block:stone"],[[-3,1,3],[1,4,1],"test:block:stone"],[[3,1,3],[1,4,1],"test:block:stone"]]}"#).unwrap();
    let assemble = |order: [ChunkPos; 4]| {
        let mut cells = std::collections::BTreeMap::new();
        let mut owners = 0;
        for pos in order {
            let plans = g.ruins(pos);
            assert!(plans.contains(&owner));
            for plan in plans {
                if plan == owner && plan.owner() == pos {
                    owners += 1;
                }
                for (at, m) in plan.fragment(pos, &layout) {
                    assert!(cells.insert(at, (plan, m)).is_none());
                }
            }
        }
        assert_eq!(owners, 1);
        assert_eq!(
            cells.values().filter(|(plan, _)| *plan == owner).count(),
            65
        );
        cells
    };
    let forward = assemble(chunks);
    chunks.reverse();
    assert_eq!(forward, assemble(chunks));
}

fn verify_fixture(json: &str) -> Result<(), craftverse_engine::terrain::RestoreError> {
    let sample: serde_json::Value = serde_json::from_str(json).unwrap();
    let g = Generator::restore(&sample["manifest"].to_string())?;
    for point in sample["samples"].as_array().unwrap() {
        let col = g.column(point[0].as_i64().unwrap(), point[1].as_i64().unwrap());
        assert_eq!(point[2], col.height);
        assert_eq!(point[3], format!("{:?}", col.surface));
    }
    Ok(())
}

#[test]
fn pinned_samples_and_version_gate() {
    use craftverse_engine::terrain::{RestoreError, VERSION};
    for (index, json) in [
        include_str!("fixtures/terrain-v1.json"),
        include_str!("fixtures/terrain-v2.json"),
        include_str!("fixtures/terrain-v3.json"),
        include_str!("fixtures/terrain-v4.json"),
        include_str!("fixtures/terrain-v5.json"),
        include_str!("fixtures/terrain-v6.json"),
        include_str!("fixtures/terrain-v7.json"),
        include_str!("fixtures/terrain-v8.json"),
        include_str!("fixtures/terrain-v9.json"),
        include_str!("fixtures/terrain-v10.json"),
        include_str!("fixtures/terrain-v11.json"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            verify_fixture(json),
            Err(RestoreError::MigrationRequired {
                saved: index as u32 + 1,
                current: VERSION
            })
        );
    }
    verify_fixture(include_str!("fixtures/terrain-v12.json")).unwrap();
    let g = Generator::new(u64::MAX);
    let original = g.manifest().unwrap();
    assert_eq!(
        Generator::restore(&original).unwrap().manifest().unwrap(),
        original
    );
    let mut saved: serde_json::Value = serde_json::from_str(&original).unwrap();
    saved["version"] = 0.into();
    assert_eq!(
        Generator::restore(&saved.to_string()).unwrap_err(),
        RestoreError::MigrationRequired {
            saved: 0,
            current: VERSION
        }
    );
    assert_eq!(
        Generator::restore("{}").unwrap_err(),
        RestoreError::InvalidSettings
    );
}

fn mountain(g: &Generator) -> craftverse_engine::terrain::RangePlan {
    (0..8).find_map(|i| g.range_plan(i, 0)).unwrap()
}

#[test]
fn ridge_profile_has_a_saddle_and_a_secondary_summit() {
    for seed in 42..52 {
        let g = Generator::new(seed);
        let plan = mountain(&g);
        let [x, z] = plan.summit;
        let peak = g.column(x, z).height;
        let saddle = (0..plan.spur)
            .map(|v| g.column(x, z + v).height)
            .min()
            .unwrap();
        let spur = g.column(x, z + plan.spur).height;
        let valley = g.column(x + 2900, z).height;
        println!(
            "seed {seed} summit=({x},{z}) ridge={peak}/{saddle}/{spur} valley={valley} rise={}",
            peak - valley
        );
        assert!(peak > spur && spur > saddle + 50 && peak - valley >= 1000);
        assert!(
            g.column(x - 900, z + plan.spur - 432).height
                > g.column(x - 900, z + plan.spur + 300).height
        );
    }
}

#[test]
fn drainage_joins_across_chunks_and_ends_in_a_level_inland_lake() {
    use craftverse_engine::terrain::{Channel, Outlet};
    for seed in 42..52 {
        let g = Generator::new(seed);
        let p = mountain(&g);
        assert_eq!(p.outlet(Channel::Tributary), Outlet::Confluence);
        assert_eq!(p.outlet(Channel::Main), Outlet::ClosedLake);
        assert_eq!(
            p.river_point(Channel::Tributary, -500),
            p.river_point(Channel::Main, -500)
        );
        for channel in [Channel::Main, Channel::Tributary] {
            let mut previous = None;
            let mut chunks = std::collections::BTreeSet::new();
            for v in p.reach(channel) {
                let [x, z] = p.river_point(channel, v).unwrap();
                let col = g.column(x, z);
                chunks.insert((x.div_euclid(16), z.div_euclid(16)));
                assert_eq!(col.water, Some(col.height + 2));
                if let Some((px, bed)) = previous {
                    assert!(x.abs_diff(px) <= 1 && col.height <= bed);
                }
                previous = Some((x, col.height));
            }
            assert!(chunks.len() > 80);
        }
        let [x, z] = p.river_point(Channel::Main, 2000).unwrap();
        assert_eq!(g.column(x, z).water, g.column(x + 120, z).water);
        assert_eq!(g.column(x, z + 160).water, None);
        assert_eq!(
            g.material(Block([x, g.column(x, z).height + 1, z])),
            Some(Material::Water)
        );
    }
}

#[test]
fn alluvial_profile_is_order_independent_and_meets_regional_edges() {
    use craftverse_engine::terrain::Channel;
    let g = Generator::new(42);
    let p = mountain(&g);
    let [rx, z] = p.river_point(Channel::Main, 0).unwrap();
    let plain: Vec<_> = (12..=300).map(|d| g.column(rx + d, z)).collect();
    assert!(
        plain.iter().all(|c| c.surface == Material::Silt
            && c.water.is_none()
            && c.height == plain[0].height)
    );
    let sample = |x| g.column(x, z);
    let forward: Vec<_> = (rx - 800..=11000).map(sample).collect();
    let mut backward: Vec<_> = (rx - 800..=11000).rev().map(sample).collect();
    backward.reverse();
    assert_eq!(forward, backward);
    assert!(
        forward
            .windows(2)
            .all(|pair| (pair[0].height - pair[1].height).abs() <= 3)
    );
    for x in -10240..=10240 {
        if x % 10240 == 0 {
            assert!((sample(x - 1).height - sample(x).height).abs() <= 1);
        }
    }
}

#[test]
fn wind_reverses_rain_shadow_without_moving_the_ground() {
    use craftverse_engine::terrain::Wind;
    let west = Generator::new(42);
    let east = west.with_wind(Wind::East);
    let [x, z] = mountain(&west).summit;
    for offset in [-800, 800] {
        let a = west.column(x + offset, z);
        let b = east.column(x + offset, z);
        println!("offset={offset} west={:?} east={:?}", a.climate, b.climate);
        assert_eq!(a.height, b.height);
        let (wet, dry) = if offset < 0 {
            (a.climate, b.climate)
        } else {
            (b.climate, a.climate)
        };
        assert!(
            wet.moisture > dry.moisture
                && wet.tree_line > dry.tree_line
                && wet.snow_line < dry.snow_line
        );
    }
    for d in -2200..2200 {
        assert_eq!(west.column(x + d, z).height, east.column(x + d, z).height);
    }
    for seed in 42..52 {
        let g = Generator::new(seed);
        let [x, z] = mountain(&g).summit;
        assert_eq!(g.column(x, z).surface, Material::Snow);
    }
}

#[test]
fn world_locks_independent_scales_without_changing_ridges_or_drainage() {
    use craftverse_engine::{
        WorldBounds,
        terrain::{Channel, OreBand, RestoreError, Scales, Wind},
        world::World,
    };
    let base = Generator::new(42);
    let large = base
        .with_scales(Scales {
            biome_m: 1440,
            ..Scales::default()
        })
        .unwrap();
    let plan = mountain(&base);
    assert_eq!(plan, mountain(&large));
    let [x, z] = plan.summit;
    let mut changes = 0;
    for dx in (-4096..4096).step_by(32) {
        for dz in (-4096..4096).step_by(32) {
            let a = base.column(x + dx, z + dz);
            let b = large.column(x + dx, z + dz);
            assert_eq!((a.height, a.water), (b.height, b.water));
            changes += usize::from(a.climate.biome != b.climate.biome);
        }
    }
    println!("biome changes={changes}/65536");
    assert!(changes > 0);
    for v in plan.reach(Channel::Main) {
        let [a, b] = plan.river_point(Channel::Main, v).unwrap();
        assert_eq!(base.column(a, b).water, large.column(a, b).water);
    }
    let custom = large
        .with_scales(Scales {
            biome_m: 1440,
            landform_percent: 150,
            detail_m: 120,
        })
        .unwrap()
        .with_wind(Wind::East)
        .with_ore(OreBand {
            per_thousand: 11,
            ..OreBand::default()
        })
        .unwrap();
    let scaled = mountain(&custom);
    assert_ne!(scaled.summit, plan.summit);
    for channel in [Channel::Main, Channel::Tributary] {
        for v in scaled.reach(channel) {
            let [x, z] = scaled.river_point(channel, v).unwrap();
            assert!(custom.column(x, z).water.is_some());
        }
    }
    let world = World::with_terrain(WorldBounds::default(), custom);
    let json = world.terrain().unwrap().manifest().unwrap();
    assert_eq!(Generator::restore(&json).unwrap(), custom);
    let mut corrupt: serde_json::Value = serde_json::from_str(&json).unwrap();
    corrupt["settings"]["scales"]["biome_m"] = 0.into();
    assert_eq!(
        Generator::restore(&corrupt.to_string()).unwrap_err(),
        RestoreError::InvalidSettings
    );
}

#[test]
fn restored_recipe_populates_a_world_with_the_same_voxels() {
    use craftverse_engine::{
        WorldBounds,
        world::{ChunkPos, World},
    };
    let seed = Generator::new(42);
    let json = seed.manifest().unwrap();
    let registry = Registry::default();
    let names: Vec<_> = (0..32)
        .map(|i| StableId::try_from(format!("terrain:block:m{i}")).unwrap())
        .collect();
    let (_, ids) = registry.palette(&names).unwrap();
    let map = |m: Material| Voxel {
        id: ids[m as usize],
        state: None,
        opaque: m != Material::Water,
    };
    let pos = ChunkPos(-1, 0);
    let bounds = WorldBounds::new(64, 144).unwrap();
    let mut world = World::with_terrain(bounds, Generator::restore(&json).unwrap());
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    let sections: Vec<_> = (4..9)
        .rev()
        .map(|y| {
            (
                y,
                world
                    .terrain()
                    .unwrap()
                    .section(Section([-1, y, 0]), map)
                    .unwrap(),
            )
        })
        .collect();
    world.load_sections(&generation, 0, sections).unwrap();
    for y in 4..9 {
        let section = Section([-1, y, 0]);
        let reference = seed.section(section, map).unwrap();
        for x in -16..0 {
            for z in 0..16 {
                for h in y * 16..y * 16 + 16 {
                    let at = Block([x, h, z]);
                    assert_eq!(world.get(at).unwrap(), reference.get(at.split().1));
                }
            }
        }
    }
}

#[test]
fn foothills_replay_at_the_landing_and_preserve_water() {
    let base = Generator::new(42);
    let hills = base.with_foothills(48).unwrap();
    let saved = hills.manifest().unwrap();
    assert_eq!(Generator::restore(&saved).unwrap(), hills);
    assert_eq!(hills.with_foothills(0), Some(base));
    assert!(base.with_foothills(65).is_none());
    assert!(Generator::restore(&saved.replace("\"foothills\":48", "\"foothills\":65")).is_err());
    let (x, z) = base.land_start();
    assert_eq!(hills.land_start(), (x, z));
    assert!(hills.column(x, z).water.is_none());
    assert!((-8..=8).any(|i| hills.column(x + i, z).height != base.column(x + i, z).height));
    let mut rise = 0;
    let mut fall = 0;
    let mut wet = 0;
    for i in -48..=48 {
        for j in -48..=48 {
            let a = base.column(x + i * 97, z + j * 97);
            let b = hills.column(x + i * 97, z + j * 97);
            assert_eq!((a.water, a.body), (b.water, b.body));
            if a.water.is_some() {
                wet += 1;
                assert_eq!(a.height, b.height);
            }
            rise = rise.max(b.height - a.height);
            fall = fall.max(a.height - b.height);
        }
    }
    assert!(rise >= 20 && fall >= 10 && wet > 0, "{rise} {fall} {wet}");
}

#[test]
fn wild_ranges_change_outline_and_keep_nearby_coasts_and_open_caves() {
    use craftverse_engine::terrain::{Highlands, WaterBody};
    let mut shapes = std::collections::BTreeSet::new();
    let mut coasts = 0;
    let mut mouths = 0;
    for seed in [0, 1, 2, 3, 42, 123] {
        let g = Generator::new(seed)
            .with_wild(true)
            .with_highlands(Some(Highlands {
                start: 400,
                percent: 145,
                ceiling: 2576,
            }))
            .unwrap()
            .with_foothills(48)
            .unwrap();
        assert_eq!(Generator::restore(&g.manifest().unwrap()).unwrap(), g);
        let plan = (-2..=2).find_map(|i| g.range_plan(i, 0)).unwrap();
        let [a, b] = plan.summit;
        // Compare normalized profiles, independent of summit altitude and position.
        let height = g.column(a, b).height;
        assert!((1850..=2576).contains(&height));
        let profile = [(700, 0), (0, 700), (-700, 0), (0, -700), (500, 500)]
            .map(|(x, z)| (height - g.column(a + x, b + z).height) * 10 / plan.rise);
        assert!(shapes.insert(profile), "{seed} {profile:?}");
        let (x, z) = g.land_start();
        let mut ocean = false;
        let mut open = false;
        for i in -50..=50 {
            for j in -50..=50 {
                let (u, v) = (x + 20 * i, z + 20 * j);
                let c = g.column(u, v);
                ocean |= c.body == Some(WaterBody::Ocean);
                if !open && c.water.is_none() {
                    let y = g.column(u + 1, v).height;
                    open = (y + 1..=c.height - 4).any(|h| {
                        [h, h + 1]
                            .iter()
                            .all(|&h| g.layer(c, Block([u, h, v])).is_none())
                    });
                }
            }
        }
        coasts += usize::from(ocean);
        mouths += usize::from(open);
    }
    eprintln!("coasts={coasts} natural cave entrances={mouths}");
    assert!(coasts >= 4 && mouths >= 2);
}
