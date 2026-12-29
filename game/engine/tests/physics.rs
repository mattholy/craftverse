use craftverse_engine::{
    coords::Block,
    physics::{Aabb, Error, Shape, Shapes, Space, UNIT as U},
    registry::{Registry, StableId},
    world::{ChunkPos, Voxel, World},
};

fn scene() -> (World, Shapes, [Voxel; 3]) {
    let mut world = World::default();
    for x in -1..=0 {
        for z in -1..=0 {
            let pos = ChunkPos(x, z);
            world.request(pos).unwrap();
            world.begin_generation(pos).unwrap();
            world.finish_generation(pos).unwrap();
        }
    }
    let names = ["solid", "slab", "mist"].map(|s| StableId::try_from(format!("test:{s}")).unwrap());
    let (_, ids) = Registry::default().palette(&names).unwrap();
    let mut shapes = Shapes::default();
    shapes.bind(ids[1], Shape::LowerSlab);
    shapes.bind(ids[2], Shape::Empty);
    (
        world,
        shapes,
        std::array::from_fn(|i| Voxel {
            id: ids[i],
            opaque: false,
            state: None,
        }),
    )
}

#[test]
fn signed_seams_slabs_and_non_solid_cells() {
    let (mut world, shapes, voxels) = scene();
    let cells = [-2, -1, 0].map(|x| Block([x, -1, 0]));
    world.edit(cells.into_iter().zip(voxels.map(Some))).unwrap();
    let s = Space {
        world: &world,
        shapes: &shapes,
    };
    let query = |y| {
        s.overlaps(Aabb::new(cells[1], [-1, y, 0], [2 * U, U, U]).unwrap())
            .unwrap()
    };
    assert_eq!(query(U / 2 - 1), cells[..2]);
    assert_eq!(query(U / 2), cells[..1]);
    assert!(query(U).is_empty());
    assert_eq!(
        Aabb::new(Block([0; 3]), [-1, -U, 0], [U; 3])
            .unwrap()
            .origin(),
        (Block([-1, -1, 0]), [U - 1, 0, 0])
    );
}

#[test]
fn invalid_or_unloaded_queries_do_not_return_partial_results() {
    let (world, shapes, _) = scene();
    let s = Space {
        world: &world,
        shapes: &shapes,
    };
    assert!(matches!(
        s.overlaps(Aabb::new(Block([15, 0, 0]), [1, 0, 0], [U; 3]).unwrap()),
        Err(Error::World(_))
    ));
    assert_eq!(
        Aabb::new(Block([0; 3]), [0; 3], [0, U, U]),
        Err(Error::InvalidBox)
    );
    assert_eq!(
        Aabb::new(Block([0; 3]), [0; 3], [i32::MAX; 3]),
        Err(Error::TooLarge)
    );
    assert_eq!(
        Aabb::new(Block([i64::MAX; 3]), [1; 3], [U; 3]),
        Err(Error::InvalidBox)
    );
}

fn actor(x: i64, y: i64, z: i64) -> Aabb {
    Aabb::new(
        Block([x, y, z]),
        [U / 4, 0, U / 4],
        [U / 2, 7 * U / 4, U / 2],
    )
    .unwrap()
}

#[test]
fn fall_slide_and_release_against_tiled_wall() {
    let (mut world, shapes, [solid, ..]) = scene();
    for z in 0..10 {
        world.set(Block([0, -1, z]), Some(solid)).unwrap();
        for y in 0..3 {
            world.set(Block([1, y, z]), Some(solid)).unwrap();
        }
    }
    let s = Space {
        world: &world,
        shapes: &shapes,
    };
    let land = s.move_body(actor(0, 40, 0), [0, -200 * U, 0], 0).unwrap();
    assert!(land.grounded);
    assert_eq!(land.body, actor(0, 0, 0));
    let slide = s.move_body(land.body, [8 * U, -100, 8 * U], U / 2).unwrap();
    assert_eq!(slide.moved, [U / 4, 0, 8 * U]);
    assert_eq!(
        s.move_body(slide.body, [-U / 4, 0, 0], 0).unwrap().body,
        actor(0, 0, 8)
    );
}

#[test]
fn diagonal_sweep_hits_isolated_pillar_and_streaming_boundary() {
    let (mut world, shapes, [solid, ..]) = scene();
    world.set(Block([0, 0, 0]), Some(solid)).unwrap();
    let s = Space {
        world: &world,
        shapes: &shapes,
    };
    let hit = s
        .move_body(actor(-12, 0, -12), [24 * U, 0, 24 * U], 0)
        .unwrap();
    assert_eq!(hit.moved, [11 * U + U / 4, 0, 24 * U]);
    assert!(s.overlaps(hit.body).unwrap().is_empty());
    assert_eq!(
        s.move_body(actor(14, 0, 4), [20 * U, 0, 0], 0)
            .unwrap()
            .moved,
        [U + U / 4, 0, 0]
    );
    assert_eq!(s.move_body(actor(0, 0, 0), [0; 3], 0), Err(Error::Embedded));
    assert_eq!(
        s.move_body(actor(0, -1023, 1), [0, -8 * U, 0], 0)
            .unwrap()
            .moved,
        [0, -U, 0]
    );
}

#[test]
fn step_requires_support_and_headroom() {
    let (mut world, shapes, [solid, slab, _]) = scene();
    world
        .edit([
            (Block([0, -1, 0]), Some(solid)),
            (Block([1, 0, 0]), Some(slab)),
        ])
        .unwrap();
    let walk = |world: &World| {
        Space {
            world,
            shapes: &shapes,
        }
        .move_body(actor(0, 0, 0), [U, -8, 0], U / 2)
        .unwrap()
    };
    let step = walk(&world);
    assert!(step.stepped && step.grounded);
    assert_eq!(step.moved, [U, U / 2, 0]);
    world.set(Block([1, 2, 0]), Some(solid)).unwrap();
    let blocked = walk(&world);
    assert!(!blocked.stepped);
    assert_eq!(blocked.moved, [U / 4, 0, 0]);
    world.set(Block([1, 2, 0]), None).unwrap();
    assert!(walk(&world).stepped);
    world.set(Block([0, -1, 0]), None).unwrap();
    assert!(!walk(&world).stepped);
}

use craftverse_engine::Camera;

#[test]
fn picks_first_shape_at_inclusive_range_with_stable_corner_normal() {
    let (mut world, shapes, [solid, _, mist]) = scene();
    let camera = Camera::new(Block([0; 3]), [0.5; 3]).unwrap();
    world
        .edit([
            (Block([-1, 0, 0]), Some(mist)),
            (Block([-2, 0, 0]), Some(solid)),
            (Block([1, 0, 0]), Some(solid)),
            (Block([2, 2, 0]), Some(solid)),
            (Block([2, 2, 2]), Some(solid)),
        ])
        .unwrap();
    let ray = |dir, reach| {
        Space {
            world: &world,
            shapes: &shapes,
        }
        .raycast(camera, dir, reach)
        .unwrap()
    };
    let west = ray([-8., 0., 0.], 1.5).unwrap();
    assert_eq!(
        (west.block, west.distance, west.normal),
        (Block([-2, 0, 0]), 1.5, [1, 0, 0])
    );
    assert!(ray([-1., 0., 0.], 1.499).is_none());
    for z in [0, 1] {
        let dir = [1., 1., z as f64];
        let hit = ray(dir, 4.).unwrap();
        assert_eq!(hit.block, Block([2, 2, 2 * z]));
        assert_eq!(hit.normal, [-1, 0, 0]);
        assert!((hit.distance - 1.5 * (2. + z as f64).sqrt()).abs() < 1e-12);
        assert_eq!(ray(dir, 4.), Some(hit));
    }
}

#[test]
fn slab_top_and_empty_upper_half_across_signed_seam() {
    let (mut world, shapes, [solid, slab, _]) = scene();
    world
        .edit([
            (Block([-1, 0, 0]), Some(slab)),
            (Block([-2, 0, 0]), Some(solid)),
        ])
        .unwrap();
    let s = Space {
        world: &world,
        shapes: &shapes,
    };
    let camera = Camera::new(Block([0; 3]), [0.5, 0.75, 0.5]).unwrap();
    assert_eq!(
        s.raycast(camera, [-1., 0., 0.], 2.).unwrap().unwrap().block,
        Block([-2, 0, 0])
    );
    let hit = s.raycast(camera, [-1., -0.25, 0.], 2.).unwrap().unwrap();
    assert_eq!(hit.normal, [0, 1, 0]);
    assert!((hit.distance - 1.0625_f64.sqrt()).abs() < 1e-12);
    let above = Camera::new(Block([-1, 1, 0]), [0.5; 3]).unwrap();
    assert!(s.raycast(above, [0., -1., 0.], 0.99).unwrap().is_none());
    assert_eq!(
        s.raycast(above, [0., -1., 0.], 1.)
            .unwrap()
            .unwrap()
            .distance,
        1.
    );
}

use craftverse_engine::physics::{Action, Actor, Rejection};

#[test]
fn rejected_interactions_leave_world_and_revision_unchanged() {
    let (mut world, shapes, [stone, ..]) = scene();
    let wall = Block([1, 1, 0]);
    let back = Block([3, 1, 0]);
    world
        .edit([(wall, Some(stone)), (back, Some(stone))])
        .unwrap();
    let pos = ChunkPos(0, 0);
    let rev = world.revision(pos);
    let mut player = Actor {
        body: actor(0, 0, 0),
        eye_height: U + U / 2,
        reach: 4.,
    };
    let east = [1., 0., 0.];
    for (action, reason) in [
        (Action::Dig(back), Rejection::WrongTarget),
        (
            Action::Place(Block([2, 1, 0]), stone),
            Rejection::WrongTarget,
        ),
        (Action::Place(Block([0, 1, 0]), stone), Rejection::Overlap),
    ] {
        assert_eq!(
            player.interact(&mut world, &shapes, east, action),
            Err(reason)
        );
    }
    player.reach = 0.49;
    assert_eq!(
        player.interact(&mut world, &shapes, east, Action::Dig(wall)),
        Err(Rejection::Miss)
    );
    player.body = actor(15, 0, 0);
    player.reach = 4.;
    assert!(matches!(
        player.interact(&mut world, &shapes, east, Action::Dig(Block([17, 1, 0]))),
        Err(Rejection::Query(Error::World(_)))
    ));
    assert_eq!(world.revision(pos), rev);
    for x in 0..=3 {
        assert_eq!(
            world.get(Block([x, 1, 0])).unwrap(),
            (x % 2 == 1).then_some(stone)
        );
    }
}

#[test]
fn dig_and_place_only_on_verified_face() {
    let (mut world, shapes, [stone, slab, mist]) = scene();
    let player = Actor {
        body: actor(0, 0, 0),
        eye_height: U + U / 2,
        reach: 4.,
    };
    let front = Block([2, 1, 0]);
    world
        .edit([(front, Some(stone)), (Block([3, 1, 0]), Some(stone))])
        .unwrap();
    let act = |world: &mut World, action| player.interact(world, &shapes, [1., 0., 0.], action);
    let dig = act(&mut world, Action::Dig(front)).unwrap();
    assert_eq!(dig.changes[&front].after, None);
    world.set(front, Some(mist)).unwrap();
    assert_eq!(
        act(&mut world, Action::Place(front, slab)),
        Err(Rejection::Occupied)
    );
    world.set(front, None).unwrap();
    let place = act(&mut world, Action::Place(front, slab)).unwrap();
    assert_eq!(place.changes.len(), 1);
    assert_eq!(world.get(front).unwrap(), Some(slab));
}
