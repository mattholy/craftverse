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
