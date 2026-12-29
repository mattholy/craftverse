use craftverse_engine::{
    WorldBounds,
    coords::{Block, Section},
    lighting::{Light, Lighting},
    registry::{BlockState, Brightness, Facing, Registry, StableId},
    world::{ChunkPos, Voxel, World},
};

const HOME: Section = Section([0, 0, 0]);
const ROOF: Block = Block([8, 10, 8]);
const CENTER: Block = Block([8, 6, 8]);

fn stone() -> Voxel {
    let name = StableId::try_from("test:stone".to_string()).unwrap();
    let (_, ids) = Registry::default().palette(&[name]).unwrap();
    Voxel {
        id: ids[0],
        state: None,
        opaque: true,
    }
}

fn lamp(level: u8) -> Voxel {
    Voxel {
        state: Some(BlockState {
            facing: Facing::Up,
            brightness: Brightness::try_from(level).unwrap(),
        }),
        ..stone()
    }
}

fn load(world: &mut World, pos: ChunkPos) {
    world.request(pos).unwrap();
    world.begin_generation(pos).unwrap();
    world.finish_generation(pos).unwrap();
}

fn cave() -> World {
    let mut world = World::default();
    load(&mut world, ChunkPos(0, 0));
    let wall = Some(stone());
    for x in 4..=12 {
        for z in 4..=12 {
            for y in 3..=10 {
                if x == 4 || x == 12 || z == 4 || z == 12 || y == 3 || y == 10 {
                    world.set(Block([x, y, z]), wall).unwrap();
                }
            }
        }
    }
    world
}

#[test]
fn sealed_cave_is_dark_even_with_daylight_outside() {
    let field = Lighting::rebuild(&cave(), [HOME]).unwrap();
    assert_eq!(field.get(CENTER), Some(Light::default()));
    assert_eq!(field.get(ROOF).unwrap().sky, 0);
    assert_eq!(field.get(Block([8, 11, 8])).unwrap().sky, 15);
}

#[test]
fn shaft_has_full_direct_sky_and_lateral_falloff_through_glass() {
    let mut world = cave();
    world
        .set(
            ROOF,
            Some(Voxel {
                opaque: false,
                ..stone()
            }),
        )
        .unwrap();
    let field = Lighting::rebuild(&world, [HOME]).unwrap();
    assert_eq!(field.get(CENTER).unwrap().sky, 15);
    assert_eq!(field.get(Block([6, 6, 9])).unwrap().sky, 12);
}

#[test]
fn closing_shaft_restores_every_cell_including_local_light() {
    let mut world = cave();
    world.set(Block([6, 6, 8]), Some(lamp(12))).unwrap();
    let before = Lighting::rebuild(&world, [HOME]).unwrap();
    assert_eq!(before.get(CENTER), Some(Light { sky: 0, local: 10 }));
    assert_eq!(before.get(Block([3, 6, 8])).unwrap().local, 0);
    let wall = world.set(ROOF, None).unwrap();
    let open = Lighting::rebuild(&world, [HOME]).unwrap();
    assert_eq!(open.get(CENTER), Some(Light { sky: 15, local: 10 }));
    world.set(ROOF, wall).unwrap();
    assert_eq!(Lighting::rebuild(&world, [HOME]).unwrap(), before);
}

#[test]
fn inactive_occluder_and_partial_world_bounds_are_respected() {
    let mut world = World::new(WorldBounds::new(5, 2000).unwrap());
    load(&mut world, ChunkPos(0, 0));
    world.set(Block([8, 1999, 8]), Some(stone())).unwrap();
    let field = Lighting::rebuild(&world, [HOME]).unwrap();
    assert_eq!(field.get(CENTER).unwrap().sky, 14);
    assert_eq!(field.get(Block([8, 4, 8])), None);
    assert_eq!(field.get(Block([8, 16, 8])), None);
    assert!(Lighting::rebuild(&world, [Section([1, 0, 0])]).is_err());
}
