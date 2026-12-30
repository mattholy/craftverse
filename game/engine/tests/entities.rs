use craftverse_engine::{
    coords::Block,
    entities::{Entities, EntityError},
    physics::{Aabb, UNIT as U},
};

fn body(x: i64, y: i64, z: i64) -> Aabb {
    Aabb::new(Block([x, y, z]), [1, 0, U / 4], [U / 2, U * 2, U / 2]).unwrap()
}

#[test]
fn retired_ids_and_links_survive_round_trip() {
    let mut group = Entities::default();
    let a = group.spawn(body(-1, 2, 0)).unwrap();
    let b = group.spawn(body(1 << 55, -2, 0)).unwrap();
    let c = group.spawn(body(0, 0, 0)).unwrap();
    group.set_motion(a, body(-17, 1, 0), [-43, 5, 0]).unwrap();
    group.set_target(a, Some(b)).unwrap();
    group.set_target(b, Some(c)).unwrap();
    group.despawn(c).unwrap();
    assert_eq!(group.get(b).unwrap().target, None);
    let bytes = group.save().unwrap();
    let mut restored = Entities::restore(&bytes).unwrap();
    assert_eq!(restored.save().unwrap(), bytes);
    assert_eq!(restored.get(a), group.get(a));
    assert_eq!(restored.get(b), group.get(b));
    assert_eq!(restored.get(a).unwrap().target, Some(b));
    assert_ne!(restored.spawn(body(0, 0, 0)).unwrap(), c);
    assert_eq!(restored.get(c), None);
    assert_eq!(
        restored.set_target(a, Some(c)),
        Err(EntityError::Missing(c))
    );
    assert_eq!(restored.despawn(c), Err(EntityError::Missing(c)));
}

#[test]
fn restore_rejects_dangling_links_duplicate_ids_and_invalid_components() {
    let mut group = Entities::default();
    group.spawn(body(0, 0, 0)).unwrap();
    group.spawn(body(1, 0, 0)).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&group.save().unwrap()).unwrap();
    for (key, value) in [
        ("target", serde_json::json!(3)),
        ("id", serde_json::json!(2)),
        ("size", serde_json::json!([0, 1, 1])),
    ] {
        let mut edited = saved.clone();
        edited["entities"][0][key] = value;
        assert!(matches!(
            Entities::restore(&serde_json::to_vec(&edited).unwrap()),
            Err(EntityError::InvalidSnapshot)
        ));
    }
}

use craftverse_engine::{
    physics::{Shapes, Space},
    world::{ChunkPos, World},
};

#[test]
fn indexed_queries_match_full_scan_after_moves_removals_and_restore() {
    let mut group = Entities::default();
    for i in 0..400 {
        let id = group
            .spawn(body(i % 73 - 36, i % 9 - 4, i * 11 % 57 - 28))
            .unwrap();
        if i % 5 == 0 {
            group.set_motion(id, body(-18, 0, 0), [0; 3]).unwrap();
        }
        if i % 13 == 0 {
            group.despawn(id).unwrap();
        }
    }
    let wide = Aabb::new(Block([-2, 0, -2]), [0; 3], [4 * U; 3]).unwrap();
    group.spawn(wide).unwrap();
    let restored = Entities::restore(&group.save().unwrap()).unwrap();
    for group in [&group, &restored] {
        for x in -40..=40 {
            let area = Aabb::new(Block([x, -2, x / 2]), [0; 3], [9 * U, 4 * U, 7 * U]).unwrap();
            let expected: Vec<_> = group
                .iter()
                .filter(|(_, c)| c.body.intersects(area))
                .map(|(id, _)| id)
                .collect();
            assert_eq!(group.nearby(area), expected);
        }
    }
}

#[test]
fn active_chunks_freeze_resume_and_deduplicate_seam_crossings() {
    let mut group = Entities::default();
    let mut world = World::default();
    let chunks = [ChunkPos(-1, 0), ChunkPos(0, 0), ChunkPos(1, 0)];
    for pos in chunks {
        let generation = world.request(pos).unwrap();
        world.begin_generation(&generation).unwrap();
        world.finish_generation(&generation).unwrap();
    }
    let space = Space {
        world: &world,
        shapes: &Shapes::default(),
    };
    let a = group.spawn(body(-1, 0, 0)).unwrap();
    let b = group.spawn(body(21, 0, 0)).unwrap();
    group.set_motion(a, body(-1, 0, 0), [U / 2, 0, 0]).unwrap();
    group.set_motion(b, body(21, 0, 0), [U, 0, 0]).unwrap();
    for _ in 0..2 {
        assert_eq!(
            group
                .step_active(&space, [chunks[0], chunks[1]], 0)
                .unwrap(),
            1
        );
    }
    assert_eq!(group.get(a).unwrap().body, body(0, 0, 0));
    assert_eq!(group.get(b).unwrap().body, body(21, 0, 0));
    assert!(group.active([chunks[0]]).is_empty());
    assert_eq!(group.step_active(&space, [chunks[2]], 0).unwrap(), 1);
    assert_eq!(group.get(b).unwrap().body, body(22, 0, 0));
    assert_eq!(group.get(a).unwrap().body, body(0, 0, 0));
}
