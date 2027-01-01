//! A timed placement blocks a cached route. Compare the full detour, including
//! callback order, the entity checkpoint and the drained notification backlog.
use craftverse_engine::{
    coords::Block,
    entities::Entities,
    navigation::{Navigator, Step},
    physics::{Aabb, Action, Actor, Shapes, Space, UNIT as U},
    registry::{Registry, StableId},
    schedule::{Event, Scheduler},
    world::{ChunkPos, Voxel, World},
};
use std::fmt::Write;

pub fn detour(out: &mut String) {
    let pos = ChunkPos(0, 0);
    let mut world = World::default();
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    world.finish_generation(&generation).unwrap();
    let (_, ids) = Registry::default()
        .palette(&[StableId::try_from("sample:block:tile".to_string()).unwrap()])
        .unwrap();
    let tile = Voxel {
        id: ids[0],
        state: None,
        opaque: true,
    };
    world
        .edit((0..=12).flat_map(|x| (0..=8).map(move |z| (Block([x, -1, z]), Some(tile)))))
        .unwrap();
    let shapes = Shapes::default();
    let body = |x, y| {
        Aabb::new(
            Block([x, y, 4]),
            [U / 4, 0, U / 4],
            [U / 2, 7 * U / 4, U / 2],
        )
        .unwrap()
    };
    let builder = Actor {
        body: body(5, 2),
        eye_height: 3 * U / 2,
        reach: 4.,
    };
    let mut actors = Entities::default();
    let walker = actors.spawn(body(2, 0)).unwrap();
    let mut path = Navigator::new(Block([10, 0, 4]), U / 2);
    let mut events = Scheduler::new(3.try_into().unwrap(), 8);
    events.sender().send(2, Event::Message(())).unwrap();
    let mut neighbors = 0;
    for tick in 0..=10 {
        let report = events
            .step(|event, sender| match event {
                Event::Message(()) => {
                    let commit = builder
                        .interact(
                            &mut world,
                            &shapes,
                            [0., -1., 0.],
                            Action::Place(Block([5, 0, 4]), tile),
                        )
                        .unwrap();
                    sender.neighbors(&commit).unwrap();
                }
                Event::Neighbor {
                    target: Block([x, y, z]),
                    ..
                } => {
                    neighbors += 1;
                    writeln!(out, "neighbor {tick} {x} {y} {z}").unwrap();
                }
            })
            .unwrap();
        if tick == 4 {
            actors = Entities::restore(&actors.save().unwrap()).unwrap();
        }
        let space = Space {
            world: &world,
            shapes: &shapes,
        };
        assert!(actors.active([pos]).contains(&walker));
        let plan = path
            .next(&space, actors.get(walker).unwrap().body, 64)
            .unwrap();
        assert_eq!(plan.replanned, tick == 0 || tick == 2);
        match plan.step {
            Step::Move(next) => actors.set_motion(walker, next, [0; 3]).unwrap(),
            Step::Arrived => assert_eq!(tick, 10),
            _ => panic!("unexpected search result"),
        }
        let Block([x, y, z]) = actors.get(walker).unwrap().body.origin().0;
        writeln!(
            out,
            "walk {tick} {x} {y} {z} {} {} {}",
            plan.expanded, report.processed, report.backlog
        )
        .unwrap();
    }
    assert_eq!(neighbors, 6);
    assert_eq!(actors.get(walker).unwrap().body, body(10, 0));
}
