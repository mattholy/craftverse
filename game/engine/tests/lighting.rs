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
    let name = StableId::try_from("test:block:stone".to_string()).unwrap();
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
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    world.finish_generation(&generation).unwrap();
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

const WEST: Section = Section([-1, 0, 0]);
const LAMP: Block = Block([-1, 8, 8]);
const BORDER: Block = Block([0, 8, 8]);

#[test]
fn incremental_edits_match_full_flood_with_competing_sources() {
    let mut world = World::default();
    load(&mut world, ChunkPos(-1, 0));
    load(&mut world, ChunkPos(0, 0));
    let active = [WEST, HOME];
    let mut field = Lighting::rebuild(&world, active).unwrap();
    let other = Block([4, 8, 8]);
    for (pos, value, expected) in [
        (LAMP, Some(lamp(15)), 14),
        (other, Some(lamp(12)), 14),
        (LAMP, None, 8),
        (other, None, 0),
    ] {
        let commit = world.edit([(pos, value)]).unwrap();
        field.apply(&world, &commit).unwrap();
        assert_eq!(field.get(BORDER).unwrap().local, expected);
        assert_eq!(field, Lighting::rebuild(&world, active).unwrap());
    }
    let small = world
        .edit([(
            BORDER,
            Some(Voxel {
                opaque: false,
                ..lamp(2)
            }),
        )])
        .unwrap();
    assert!(field.apply(&world, &small).unwrap() < 100);
    assert_eq!(field, Lighting::rebuild(&world, active).unwrap());
    assert_eq!(field.apply(&world, &Default::default()).unwrap(), 0);
}

#[test]
fn unloading_then_reloading_neighbor_drops_old_light_and_can_relight() {
    let mut world = World::default();
    let west = ChunkPos(-1, 0);
    load(&mut world, west);
    load(&mut world, ChunkPos(0, 0));
    world.set(LAMP, Some(lamp(15))).unwrap();
    world.begin_save(west).unwrap().confirm();
    let mut field = Lighting::rebuild(&world, [HOME, WEST]).unwrap();
    field.unload(west);
    world.unload(west).unwrap();
    assert_eq!(field.get(LAMP), None);
    assert_eq!(field, Lighting::rebuild(&world, [HOME]).unwrap());
    assert!(field.activate(&world, WEST).is_err());
    load(&mut world, west);
    field.activate(&world, WEST).unwrap();
    assert_eq!(field.get(BORDER).unwrap().local, 0);
    assert_eq!(field, Lighting::rebuild(&world, [HOME, WEST]).unwrap());
    field.deactivate(HOME);
    let change = world.edit([(LAMP, Some(lamp(10)))]).unwrap();
    field.apply(&world, &change).unwrap();
    field.activate(&world, HOME).unwrap();
    assert_eq!(field.get(BORDER).unwrap().local, 9);
    assert_eq!(field, Lighting::rebuild(&world, [HOME, WEST]).unwrap());
}

#[test]
fn multi_edit_changes_sky_below_inactive_roof_and_across_vertical_seam() {
    let mut world = cave();
    let active = [HOME, Section([0, -1, 0])];
    let mut field = Lighting::rebuild(&world, active).unwrap();
    let high = Block([8, 1000, 8]);
    let low = Block([5, 0, 5]);
    for batch in [
        [(ROOF, None), (low, Some(lamp(7)))],
        [(high, Some(stone())), (low, None)],
        [(high, None), (ROOF, Some(stone()))],
    ] {
        let commit = world.edit(batch).unwrap();
        field.apply(&world, &commit).unwrap();
        assert_eq!(field, Lighting::rebuild(&world, active).unwrap());
    }
}

#[test]
fn uniform_transparent_sections_match_rebuild_on_attach_edit_and_unload() {
    use craftverse_engine::world::SectionData;
    let mut world = World::default();
    let water = Voxel {
        opaque: false,
        ..stone()
    };
    let ticket = world.request(ChunkPos(0, 0)).unwrap();
    world.begin_generation(&ticket).unwrap();
    world
        .load_sections(&ticket, 0, [(0, SectionData::filled(water))])
        .unwrap();
    let west = Section([-1, 0, 0]);
    load(&mut world, ChunkPos(-1, 0));
    world.set(Block([-1, 5, 4]), Some(lamp(12))).unwrap();
    world.set(Block([-1, 9, 4]), Some(stone())).unwrap();
    let mut field = Lighting::rebuild(&world, [west]).unwrap();
    field.activate(&world, HOME).unwrap();
    assert_eq!(field.get(Block([0, 5, 4])).unwrap().local, 11);
    assert_eq!(field, Lighting::rebuild(&world, [HOME, west]).unwrap());
    for cell in [Some(stone()), None, Some(water)] {
        let commit = world.edit([(ROOF, cell)]).unwrap();
        field.apply(&world, &commit).unwrap();
        assert_eq!(field, Lighting::rebuild(&world, [HOME, west]).unwrap());
        assert_eq!(world.heights(8, 8).unwrap().surface, Some(15));
    }
    field.deactivate(west);
    assert_eq!(field, Lighting::rebuild(&world, [HOME]).unwrap());
}
