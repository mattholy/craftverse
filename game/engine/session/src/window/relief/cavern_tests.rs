use super::*;
use serde_json::{Value, json};

fn selection(rules: Value) -> String {
    let mut s = tests::custom("shoal:world:abyss");
    let file = &mut s["packages"][0]["game"];
    let mut game: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
    game["cavernFeatures"] = rules;
    *file = json!(game.to_string());
    s.to_string()
}

fn grove() -> Value {
    json!({
        "biome":"shoal:biome:flats",
        "ground":["shoal:block:crust"],
        "canopy":{
            "stem":"shoal:block:duct",
            "light":"shoal:block:crate",
            "cap":"shoal:block:salt_brick",
            "density":100
        },
        "cover":[["shoal:block:carrots",9]],
        "ceiling":["shoal:block:beacon",6]
    })
}

#[test]
fn invalid_growth_does_not_reach_the_world() {
    for rules in [
        json!([grove(), grove()]),
        json!([{"biome":"shoal:biome:missing","ground":["shoal:block:crust"]}]),
        json!([{"biome":"shoal:biome:flats","ground":["shoal:item:crust"]}]),
        json!([{"biome":"shoal:biome:flats","ground":["shoal:block:crust"],"ceiling":["dune:block:ripple",5]}]),
        json!([{"biome":"shoal:biome:flats","ground":["shoal:block:crust"],"cover":[["shoal:block:beacon",0]]}]),
        {
            let mut f = grove();
            f["canopy"]["density"] = json!(101);
            json!([f])
        },
        {
            let mut f = grove();
            f["canopy"]["cap"] = json!("shoal:block:missing");
            json!([f])
        },
    ] {
        assert!(Play::open(42, true, &selection(rules)).is_none());
    }
    for (key, value) in [
        ("height", json!([5, 14, 27])),
        ("height", json!([7, 14, 33])),
        ("height", json!([8, 7, 20])),
        ("height", json!([7, 16, 13])),
        ("thick", json!(101)),
    ] {
        let mut rule = grove();
        rule["canopy"][key] = value;
        assert!(Play::open(42, true, &selection(json!([rule]))).is_none());
    }
}

#[test]
fn independent_grove_controls_height_and_grounded_side_stems() {
    for thick in [0, 100] {
        let mut rule = grove();
        rule["canopy"]["height"] = json!([12, 12, 12]);
        rule["canopy"]["thick"] = json!(thick);
        let mut p = Play::open(42, true, &selection(json!([rule]))).unwrap();
        while p.stream() {}
        let d = p.sampler().unwrap();
        let stem = p.voxel(p.materials.initial["shoal:block:duct"]);
        let cap = p.voxel(p.materials.initial["shoal:block:salt_brick"]);
        let read = |x, y, z| p.world.get(Block([x, y, z])).ok().flatten();
        let mut trunks = 0;
        let mut arms = 0;
        for &ChunkPos(i, j) in &p.loaded {
            for x in i * SIDE..(i + 1) * SIDE {
                for z in j * SIDE..(j + 1) * SIDE {
                    for (_, floor, _) in d.cavern_column(x, z).spans() {
                        if read(x, floor + 1, z) != Some(stem) {
                            continue;
                        }
                        if read(x, floor + 11, z) == Some(stem) {
                            assert!((1..=11).all(|h| read(x, floor + h, z) == Some(stem)));
                            assert_eq!(read(x, floor + 12, z), Some(cap));
                            trunks += 1;
                        } else {
                            assert!(read(x, floor, z).is_some());
                            assert!((1..=9).all(|h| read(x, floor + h, z) == Some(stem)));
                            let neighbours = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)];
                            if neighbours.iter().all(|&(u, v)| {
                                p.loaded.contains(&ChunkPos::from(Block([u, floor, v])))
                            }) {
                                assert!(neighbours.iter().any(|&(u, v)| {
                                    (1..=11).all(|h| read(u, floor + h, v) == Some(stem))
                                }));
                            }
                            arms += 1;
                        }
                    }
                }
            }
        }
        assert!(trunks > 0);
        assert_eq!(arms > 0, thick > 0);
    }
}

#[test]
fn independent_crown_crosses_a_chunk_seam_and_edits_survive_reload() {
    let selection = selection(json!([grove()]));
    let open = || Play::open(42, true, &selection).unwrap();
    let mut p = open();
    assert!(!p.package_lock().contains("craftverse"));
    while p.stream() {}
    for dy in 0..3 {
        let [x, y, z] = p.spawn_point.0;
        assert!(p.world.get(Block([x, y + dy, z])).unwrap().is_none());
    }

    let get = |b| p.world.get(b).ok().flatten().map(|v| v.id.index() as usize);
    let stem = p.materials.initial["shoal:block:duct"];
    let cap = p.materials.initial["shoal:block:salt_brick"];
    let d = p.sampler().unwrap();
    let mut across = None;
    'seek: for &ChunkPos(i, j) in &p.loaded {
        for z in j * SIDE..(j + 1) * SIDE {
            for (x, dx) in [(i * SIDE, -1), ((i + 1) * SIDE - 1, 1)] {
                let c = d.cavern_column(x, z);
                for (_, floor, _) in c.spans() {
                    if get(Block([x, floor + 1, z])) != Some(stem) {
                        continue;
                    }
                    for y in floor + 6..=floor + 32 {
                        let target = Block([x + dx, y, z]);
                        let root = Block([x, y, z]);
                        if get(root) == Some(cap)
                            && get(target) == Some(cap)
                            && get(Block([x + dx, y + 1, z])).is_none()
                            && get(Block([x + dx, y + 2, z])).is_none()
                        {
                            assert_ne!(ChunkPos::from(target), ChunkPos::from(root));
                            assert!(d.sample(target).unwrap().material.is_none());
                            across = Some((root, target));
                            break 'seek;
                        }
                    }
                }
            }
        }
    }
    let (root, target @ Block([x, y, z])) =
        across.expect("cap extends from a stem into the next chunk");
    p.actor.body = p.game.actor.body(Block([x, y + 1, z])).unwrap();
    p.rebuild();
    assert_eq!(p.pick(0., -1.56).unwrap().block, target);
    assert!(p.edit(0., -1.56, false, 0));
    let mut q = open();
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert!(q.restore_player(&p.player()));
    while q.stream() {}
    assert_eq!(q.world.get(target).unwrap(), None);
    assert_eq!(q.world.get(root).unwrap(), Some(q.voxel(cap)));
}

#[test]
fn both_groves_cover_multiple_shelves_and_keep_rock_and_liquid_intact() {
    let mut p = Play::new(2027, true);
    p.change_instance(
        p.destination(&"craftverse:world:nether".to_owned().try_into().unwrap())
            .unwrap(),
    );
    let d = p.sampler().unwrap();
    for (soil, stem, cap, roots, vine, step) in [
        (
            Material::EmberSoil,
            "crimson_stem",
            "nether_wart_block",
            "crimson_roots",
            "weeping_vines",
            -1,
        ),
        (
            Material::BlueSoil,
            "warped_stem",
            "warped_wart_block",
            "warped_roots",
            "twisting_vines",
            1,
        ),
    ] {
        let mut found = BTreeSet::new();
        let mut levels = BTreeSet::new();
        let mut heights = BTreeSet::new();
        let mut skirts = BTreeSet::new();
        let body = format!("{vine}_plant");
        let mut chunks = 0;
        'sample: for i in (-40..40).step_by(4) {
            for j in (-40..40).step_by(4) {
                let c = d.cavern_column(i * SIDE, j * SIDE);
                if !c.spans().any(|(_, _, m)| m == soil) {
                    continue;
                }
                let pos = ChunkPos(i, j);
                let rows = p.sections(pos, &p.columns(pos));
                chunks += 1;
                for x in i * SIDE..(i + 1) * SIDE {
                    for z in j * SIDE..(j + 1) * SIDE {
                        let col = d.cavern_column(x, z);
                        let read = |y| {
                            let (s, l) = Block([x, y, z]).split();
                            rows.get(&s.0[1]).and_then(|r| r.get(l))
                        };
                        let name = |y| {
                            read(y)
                                .map(|v| p.materials.entries[v.id.index() as usize].state.id.name())
                        };
                        for (lo, hi, m) in col.spans() {
                            for y in [lo, hi] {
                                let id = d
                                    .cavern_at(Block([x, y, z]), &col)
                                    .mineral
                                    .map(|id| p.materials.initial[id])
                                    .unwrap_or_else(|| p.relief_material(&d, m));
                                assert_eq!(read(y), Some(p.voxel(id)));
                            }
                            if m != soil {
                                continue;
                            }
                            if name(hi + 1) == Some(stem) {
                                let height = (1..=32)
                                    .take_while(|h| name(hi + h) == Some(stem))
                                    .count() as i64;
                                let tip = name(hi + height + 1);
                                assert!(
                                    tip == Some(cap) || tip == Some("shroomlight"),
                                    "broken {stem} at {x} {hi} {z}"
                                );
                                heights.insert(height);
                                levels.insert(hi.div_euclid(50));
                            }
                            for y in hi + 1..=hi + 32 {
                                if col.material(y).is_some() {
                                    break;
                                }
                                if let Some(id) = name(y) {
                                    if id == cap || id == "shroomlight" {
                                        // The uphill edge must leave at least three cells
                                        // above the rock even when a vine hangs below it.
                                        assert!(y - hi >= 4);
                                        let is_cap = |k| {
                                            name(k) == Some(cap) || name(k) == Some("shroomlight")
                                        };
                                        if !is_cap(y - 1) && name(y - 1) != Some(stem) {
                                            skirts.insert((y..).take_while(|&k| is_cap(k)).count());
                                        }
                                    }
                                    if id == body || id == vine {
                                        let prev = name(y - step);
                                        if prev != Some(body.as_str()) {
                                            if step < 0 {
                                                assert!(
                                                    prev == Some(cap)
                                                        || prev == Some("shroomlight")
                                                );
                                            } else {
                                                assert_eq!(y, hi + 1);
                                            }
                                        }
                                        let next = name(y + step);
                                        assert_eq!(
                                            id == body,
                                            next == Some(body.as_str()) || next == Some(vine)
                                        );
                                    }
                                    found.insert(id);
                                }
                            }
                        }
                    }
                }
                if chunks == 6 {
                    break 'sample;
                }
            }
        }
        assert!(levels.len() >= 2, "{levels:?}");
        assert!(heights.len() >= 5, "{heights:?}");
        assert!(
            skirts.contains(&1) && skirts.iter().any(|&n| n >= 4),
            "{skirts:?}"
        );
        for id in [stem, cap, roots, vine, body.as_str(), "shroomlight"] {
            assert!(found.contains(id), "{id} missing in {found:?}");
        }
    }
}
