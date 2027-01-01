use craftverse_engine::{
    coords::Block,
    streaming::{SAMPLE_STEP, TILE_SIDE, horizon_tile},
    terrain::{Generator, Material, dimensions::Realm},
    world::ChunkPos,
};

#[test]
fn uncached_ridge_shore_and_negative_tiles_match_fine_samples() {
    let c = craftverse_content::catalog();
    let mut w = Realm::new(
        "test:save:far".to_string().try_into().unwrap(),
        &c,
        "craftverse:template:standard",
        Generator::new(42),
    )
    .unwrap();
    let d = w.get_mut("craftverse:world:overworld").unwrap();
    let mut peak = (0, 0, 0);
    let mut ocean = false;
    for tx in [31, 32, 33, 70, -1, 0] {
        for tz in [0, 8, 9, 10] {
            let tile = horizon_tile(d, ChunkPos(tx, tz)).unwrap();
            for (index, code) in tile.into_iter().enumerate() {
                let x = (tx * TILE_SIDE + index as i64 % TILE_SIDE) * SAMPLE_STEP;
                let z = (tz * TILE_SIDE + index as i64 / TILE_SIDE) * SAMPLE_STEP;
                let h = code as i16 as i64;
                let top = d.sample(Block([x, h, z])).unwrap();
                assert!(top.material.is_some());
                assert!(d.sample(Block([x, h + 1, z])).unwrap().material.is_none());
                if code & (1 << 16) != 0 {
                    assert_eq!(top.material, Some(Material::Water));
                    ocean = true;
                }
                if h > peak.1 {
                    peak = (x, h, z);
                }
            }
        }
    }
    println!("coarse summit={peak:?}");
    assert!(
        ocean
            && peak.0.abs_diff(16843) < 32
            && peak.2.abs_diff(5046) < 32
            && peak.1.abs_diff(2531) < 32
    );
    assert_eq!(d.storage().residency(-64..=191).sections, 0);
}

#[test]
fn independent_dimensions_share_workers_and_reclaim_real_payloads() {
    use craftverse_engine::{
        coords::Section,
        streaming::{Budget, Capacity, Layer, Radii, Subscriptions, View, WindowLimits},
        world::VOLUME,
    };
    let c = craftverse_content::catalog();
    let w = Realm::new(
        "test:save:far".to_string().try_into().unwrap(),
        &c,
        "craftverse:template:standard",
        Generator::new(42),
    )
    .unwrap();
    let view = View {
        center: ChunkPos(0, 0),
        heading: [0, -1],
    };
    let window = |id| {
        view.window(
            w.get(id).unwrap().scope().clone(),
            0,
            Radii {
                simulation: None,
                detail: Some(0),
                horizon: Some(0),
            },
            WindowLimits::default(),
        )
        .unwrap()
    };
    let bytes = 2 * (Layer::Section(0).bytes() + Layer::Horizon.bytes());
    let mut s = Subscriptions::new(
        Budget {
            workers: 2,
            entries: 8,
            queued: 2,
            bytes,
        },
        0,
    );
    s.update(1, Some(window("craftverse:world:overworld")))
        .unwrap();
    s.update(2, Some(window("craftverse:world:nether")))
        .unwrap();
    assert_eq!(
        s.update(3, Some(window("craftverse:world:end"))),
        Err(Capacity::Bytes)
    );
    for turn in 0..8 {
        let mut data = vec![];
        while let Some(t) = s.dispatch() {
            let k = t.key();
            let d = w.get(k.scope.instance.as_str()).unwrap();
            let payload = match k.layer {
                Layer::Section(y) => {
                    let mut out = vec![0; VOLUME];
                    d.visit_section(Section([k.pos.0, y, k.pos.1]), |local, m| {
                        out[local.index()] = m as i32 + 1
                    })
                    .unwrap();
                    out.into_boxed_slice()
                }
                Layer::Horizon => horizon_tile(d, k.pos).unwrap(),
                _ => unreachable!(),
            };
            data.push((k.clone(), payload.clone()));
            assert!(s.finish(t, payload));
        }
        assert_eq!(s.stats().ready, 4);
        assert_eq!(s.stats().reserved_bytes, bytes);
        for (k, payload) in data {
            let id = if k.scope.instance.as_str() == "craftverse:world:nether" {
                2
            } else {
                1
            };
            assert_eq!(s.get(id, &k), Some(payload.as_ref()));
            assert!(s.get(3 - id, &k).is_none());
        }
        s.update(
            1,
            Some(window(if turn % 2 == 0 {
                "craftverse:world:end"
            } else {
                "craftverse:world:overworld"
            })),
        )
        .unwrap();
    }
    s.update(1, None).unwrap();
    s.update(2, None).unwrap();
    assert_eq!(s.stats().reserved_bytes, 0);
}
