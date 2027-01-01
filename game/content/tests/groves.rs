//! Inspect the final occupied cells, including pieces covered by later parts.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type Point = [i32; 3];
type Part = (Point, Point, String);

fn connected(mut cells: BTreeSet<Point>) -> bool {
    let mut pending = vec![[0; 3]];
    while let Some(p) = pending.pop() {
        if !cells.remove(&p) {
            continue;
        }
        for axis in 0..3 {
            for step in [-1, 1] {
                let mut neighbour = p;
                neighbour[axis] += step;
                pending.push(neighbour);
            }
        }
    }
    cells.is_empty()
}

#[test]
fn tree_variants_have_distinct_shapes_and_continuous_wood_from_the_root() {
    let game: Value = serde_json::from_str(include_str!("../game.json")).unwrap();
    let mut forests = BTreeSet::new();
    for group in game["landmarks"].as_array().unwrap() {
        let mut silhouettes = BTreeSet::new();
        let biomes = &group["cluster"]["biomes"];
        for variant in std::iter::once(&group["parts"])
            .chain(group["variants"].as_array().into_iter().flatten())
        {
            let parts: Vec<Part> = serde_json::from_value(variant.clone()).unwrap();
            let mut blocks = BTreeMap::new();
            for ([x, y, z], [w, h, d], id) in &parts {
                for i in *x..x + w {
                    for j in *y..y + h {
                        for k in *z..z + d {
                            blocks.insert([i, j, k], id.as_str());
                        }
                    }
                }
            }
            if !blocks.values().any(|b| b.ends_with("_log")) {
                continue;
            }
            let wood: BTreeSet<_> = blocks
                .iter()
                .filter_map(|(p, b)| b.ends_with("_log").then_some(*p))
                .collect();
            assert!(connected(wood), "unrooted branch in {biomes}");
            assert!(
                blocks.values().any(|b| b.ends_with("_leaves")),
                "missing crown in {biomes}"
            );
            let cells = blocks.into_keys().collect::<BTreeSet<_>>();
            assert!(connected(cells.clone()), "floating crown in {biomes}");
            assert!(silhouettes.insert(cells), "duplicate geometry in {biomes}");
        }
        if !silhouettes.is_empty() {
            assert!(silhouettes.len() >= 2, "single tree form in {biomes}");
            forests.extend(
                biomes
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| b.as_str().unwrap()),
            );
        }
    }
    for id in [
        "woodland",
        "tall_silverwood",
        "blossom",
        "elder_fir",
        "savanna",
        "rainforest",
        "tidal_grove",
    ] {
        assert!(
            forests.contains(format!("craftverse:biome:{id}").as_str()),
            "{id}"
        );
    }
}
