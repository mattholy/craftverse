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
