use super::*;

// Exercise the same ray, command validation, collision and dirty journal as the
// player. Only the initial camera position is chosen by the test.
fn dig(p: &mut Play, target: Block, pitch: f32) {
    assert_eq!(p.pick(0., pitch).unwrap().block, target);
    let event = p.request_edit(0., pitch, false, "").unwrap();
    assert_eq!(p.commit_edit(&event), "ok", "dig {target:?}");
    assert_eq!(p.world.get(target).unwrap(), None);
}

fn descend(p: &mut Play, start: Block, distance: i64) -> Block {
    p.actor.body = p.game.actor.body(start).unwrap();
    p.rebuild();
    while p.stream() {}
    assert!(p.space().overlaps(p.actor.body).unwrap().is_empty());
    assert!(p.bind_world("local:save:shaft"));
    let [x, y, z] = start.0;
    for depth in 1..=distance {
        let floor = Block([x, y - depth, z]);
        dig(p, floor, -1.56);
        for _ in 0..30 {
            p.step(0., 0., 0., false, false, false);
            if p.walking_surface() {
                break;
            }
        }
        assert!(p.walking_surface());
        assert_eq!(p.actor.body.origin().0, floor);
        if p.game.layers.caves && depth % 13 == 0 {
            while p.stream() {}
        }
    }
    p.actor.body.origin().0
}

fn reload(mut p: Play, mut q: Play) -> Play {
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert!(q.restore_player(&p.player()));
    assert_eq!(q.window.journal, p.window.journal);
    q
}

#[test]
fn shoal_digs_through_compressed_rock_and_across_negative_chunk_boundary() {
    let selection = ecology::tests::selection().to_string();
    let open = || Play::open(42, true, &selection).unwrap();
    let mut p = open();
    assert!(!p.game.layers.caves);
    let x = (p.home.0 + 1) * SIDE - 1;
    let z = p.spawn_point.0[2];
    assert!(x < -SIDE && z < 0);
    let start = Block([x, p.generator.column(x, z).height + 1, z]);
    let Block([_, y, _]) = descend(&mut p, start, 80);
    let across = Block([x + 1, y + 1, z]);
    let neighbor = ChunkPos::from(across);
    assert_ne!(neighbor, p.home);
    while !p.loaded.contains(&neighbor) {
        assert!(p.stream());
    }
    dig(&mut p, across, 0.);

    let mut q = reload(p, open());
    while !q.loaded.contains(&neighbor) {
        assert!(q.stream());
    }
    assert_eq!(q.world.get(across).unwrap(), None);
    assert!(q.world.get(Block([x + 1, y, z])).unwrap().unwrap().opaque);
    for h in y..start.0[1] {
        assert_eq!(q.world.get(Block([x, h, z])).unwrap(), None);
    }
    let base = q.voxel(q.materials.initial[&q.game.layers.base]);
    let bottom = q.bounds.heights().start;
    for h in bottom..y {
        assert_eq!(q.world.get(Block([x, h, z])).unwrap(), Some(base));
    }
    let deepest = q
        .world
        .chunk(q.home)
        .unwrap()
        .sections()
        .find(|(sy, _)| *sy == bottom.div_euclid(SIDE))
        .unwrap()
        .1;
    assert_eq!(deepest.uniform(), Some(base));
    assert_eq!(deepest.bits_per_cell(), 0);
}

#[test]
fn natural_cave_floor_can_be_mined_across_multiple_geological_windows() {
    let mut p = Play::new(42, true);
    assert!(p.game.layers.caves);
    // Start in a natural air pocket with enough continuous deep rock below
    // to leave the initial sampling band by digging straight down.
    let g = p.generator;
    let start = (-32..0)
        .find_map(|x| {
            let z = -8;
            let c = g.column(x, z);
            let layer = |h| g.layer(c, Block([x, h, z]));
            (-940..-560)
                .find(|&y| {
                    layer(y).is_none()
                        && layer(y + 1).is_none()
                        && (1..=41).all(|n| !matches!(layer(y - n), None | Some(Material::Water)))
                })
                .map(|y| Block([x, y, z]))
        })
        .unwrap();
    let Block([x, y, z]) = descend(&mut p, start, 40);
    assert!(p.window.deep.unwrap() < start.0[1] - 24);
    let next = Block([x, y - 1, z]);
    let before = p.world.get(next).unwrap().unwrap();
    let mut q = reload(p, Play::new(42, true));
    assert_eq!(q.world.get(next).unwrap(), Some(before));
    assert_eq!(q.pick(0., -1.56).unwrap().block, next);
    assert!(q.bind_world("local:save:shaft"));
    while q.stream() {}
    dig(&mut q, next, -1.56);
    q.actor.body = q.game.actor.body(start).unwrap();
    assert!(q.stream());
    assert_eq!(q.world.get(Block([x, start.0[1] - 1, z])).unwrap(), None);
    assert!(q.world.get(Block([x, y, z])).unwrap().is_none());
}
