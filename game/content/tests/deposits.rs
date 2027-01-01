use craftverse_content::catalog;
use craftverse_engine::{
    coords::{Block, SIDE, Section},
    terrain::{
        Generator, Material,
        dimensions::{Catalog, Realm},
    },
    world::ChunkPos,
};
use std::collections::BTreeMap;

fn realm(catalog: &Catalog, seed: u64) -> Realm<'_> {
    Realm::new(
        "test:save:mines".to_owned().try_into().unwrap(),
        catalog,
        "craftverse:template:standard",
        Generator::new(seed),
    )
    .unwrap()
}

#[test]
fn deposits_match_point_queries_and_clipped_sections_across_seams() {
    let catalog = catalog();
    let world = realm(&catalog, 2027);
    let d = world.get("craftverse:world:nether").unwrap();
    let mut map = BTreeMap::new();
    for i in [-1, 0] {
        for j in [-1, 0] {
            let mut batch = d.cavern_deposits(ChunkPos(i, j), -512..=1535);
            for x in i * SIDE..(i + 1) * SIDE {
                for z in j * SIDE..(j + 1) * SIDE {
                    let col = d.cavern_column(x, z);
                    batch.column(x, z, &col, |y, id| {
                        let at = Block([x, y, z]);
                        assert_eq!(d.cavern_at(at, &col).mineral, Some(id));
                        assert!(map.insert(at, id).is_none());
                    });
                }
            }
            for sy in [-32, -22, -17, -16, 0, 10, 34, 85, 95] {
                let s = Section([i, sy, j]);
                let mut visited = 0;
                d.visit_section(s, |l, m| {
                    let at = s.block(l).unwrap();
                    let expected = map.get(&at).copied();
                    assert_eq!(m == Material::Ore, expected.is_some(), "{at:?}");
                    if m == Material::Ore {
                        visited += 1;
                        assert_eq!(d.sample(at).unwrap().mineral, expected);
                    }
                })
                .unwrap();
                assert_eq!(visited, map.keys().filter(|at| at.split().0 == s).count());
            }
        }
    }
    assert!(
        map.iter()
            .any(|(&Block([x, y, z]), id)| x == 0 && map.get(&Block([-1, y, z])) == Some(id))
    );
    assert!(
        map.iter()
            .any(|(&Block([x, y, z]), id)| z == 0 && map.get(&Block([x, y, -1])) == Some(id))
    );
}

#[test]
fn nether_ores_follow_their_hosts_and_debris_is_buried_and_concentrated() {
    use Material::*;
    let catalog = catalog();
    let mut totals = [0usize; 3];
    for seed in [42, 2027, 18733] {
        let w = realm(&catalog, seed);
        let d = w.get("craftverse:world:nether").unwrap();
        let mut counts = [0; 3];
        let mut peaks = [0; 3];
        let mut delta = [0; 2];
        let mut bare = [false; 2];
        for i in -4..4 {
            for j in -4..4 {
                let pos = ChunkPos(i * 19, j * 23);
                let mut batch = d.cavern_deposits(pos, -512..=1535);
                for x in pos.0 * SIDE..(pos.0 + 1) * SIDE {
                    for z in pos.1 * SIDE..(pos.1 + 1) * SIDE {
                        let col = d.cavern_column(x, z);
                        batch.column(x, z, &col, |y, id| {
                            let m = col.material(y).unwrap();
                            let k = match id.name() {
                                "nether_quartz_ore" => 0,
                                "nether_gold_ore" => 1,
                                "ancient_debris" => 2,
                                _ => panic!("{id:?}"),
                            };
                            counts[k] += 1;
                            let neighbours = || {
                                col.material(y - 1).is_some()
                                    && col.material(y + 1).is_some()
                                    && [[-1, 0], [1, 0], [0, -1], [0, 1]].into_iter().all(
                                        |[dx, dz]| {
                                            d.cavern_column(x + dx, z + dz).material(y).is_some()
                                        },
                                    )
                            };
                            if k == 2 {
                                assert!((-384..=1392).contains(&y));
                                assert!(matches!(m, CavernRock | Basalt | Blackstone));
                                assert!(neighbours(), "exposed debris at {x} {y} {z}");
                                match y {
                                    -320..=-193 => peaks[0] += 1,
                                    -128..=-1 => peaks[1] += 1,
                                    1.. => peaks[2] += 1,
                                    _ => {}
                                }
                            } else {
                                assert!(matches!(m, CavernRock | Ash));
                                assert!((-352..=1360).contains(&y));
                                if !bare[k] && !neighbours() {
                                    bare[k] = true;
                                }
                                if d.cavern_at(Block([x, y, z]), &col).biome.unwrap().id.name()
                                    == "basalt_deltas"
                                {
                                    delta[k] += 1;
                                }
                            }
                        });
                    }
                }
            }
        }
        eprintln!(
            "seed={seed} quartz/gold/debris={counts:?} peak/near-sea/above={peaks:?} delta={delta:?}"
        );
        assert!(counts[0] > counts[1] && counts[1] > counts[2] * 8);
        assert!(peaks[0] > peaks[1] * 3 && peaks[1] > 0 && peaks[2] > 0);
        assert!(delta.into_iter().all(|n| n > 0) && bare == [true; 2]);
        for k in 0..3 {
            totals[k] += counts[k];
        }
    }
    eprintln!("192 chunks: {totals:?}");
}
