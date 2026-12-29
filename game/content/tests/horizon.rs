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
        "test:far".to_string().try_into().unwrap(),
        &c,
        "craftverse:standard",
        Generator::new(42),
    )
    .unwrap();
    let d = w.get_mut("craftverse:home").unwrap();
    let mut peak = (0, 0, 0);
    let mut ocean = false;
    for tx in [9, 10, 11, 70, -1, 0] {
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
            && peak.0.abs_diff(5371) < 32
            && peak.2.abs_diff(5031) < 32
            && peak.1.abs_diff(1755) < 32
    );
    assert_eq!(d.storage().residency(-64..=191).sections, 0);
}
