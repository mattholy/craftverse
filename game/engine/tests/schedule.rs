use craftverse_engine::{
    coords::Block,
    registry::{Registry, StableId},
    schedule::{Event, Event::Message, ScheduleError, Scheduler},
    world::{ChunkPos, Voxel, World},
};

fn trace() -> Vec<(u64, Event<char>)> {
    let mut world = World::default();
    let pos = ChunkPos(0, 0);
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    world.finish_generation(&generation).unwrap();
    let (_, ids) = Registry::default()
        .palette(&[StableId::try_from("test:block:post".to_string()).unwrap()])
        .unwrap();
    let stone = Some(Voxel {
        id: ids[0],
        state: None,
        opaque: true,
    });
    let commit = world
        .edit([(Block([1, 0, 0]), stone), (Block([0, 0, 0]), stone)])
        .unwrap();
    let mut queue = Scheduler::new(5.try_into().unwrap(), 16);
    let mut sender = queue.sender();
    sender.send(1, Message('a')).unwrap();
    sender.send(0, Message('b')).unwrap();
    sender.send(1, Message('c')).unwrap();
    assert_eq!(sender.neighbors(&commit), Ok(12));
    assert_eq!(sender.neighbors(&commit), Err(ScheduleError::Full));
    let mut trace = Vec::new();
    for tick in 0..5 {
        let stats = queue
            .step(|event, out| {
                trace.push((tick, event));
                if event == Message('b') {
                    out.send(1, Message('d')).unwrap();
                }
            })
            .unwrap();
        assert_eq!(stats.tick, tick);
        if tick == 0 {
            assert_eq!((stats.processed, stats.backlog, stats.pending), (5, 8, 11));
        }
        if tick == 4 {
            assert_eq!(stats.pending, 0);
        }
    }
    trace
}

#[test]
fn stable_tick_fifo_includes_commit_notifications_and_timers() {
    let events = trace();
    assert_eq!(events, trace());
    assert_eq!(events[0], (0, Message('b')));
    assert_eq!(
        events[1],
        (
            0,
            Event::Neighbor {
                source: Block([0; 3]),
                target: Block([-1, 0, 0])
            }
        )
    );
    assert_eq!(
        events[13..],
        [(2, Message('a')), (2, Message('c')), (3, Message('d'))]
    );
}

#[test]
fn feedback_is_bounded_and_does_not_starve_a_due_timer() {
    let mut queue = Scheduler::new(7.try_into().unwrap(), 2);
    queue.sender().send(0, Message(1)).unwrap();
    queue.sender().send(2, Message(2)).unwrap();
    let mut seen = Vec::new();
    for tick in 0..100 {
        let report = queue
            .step(|event, out| {
                if event == Message(2) {
                    seen.push(tick);
                } else {
                    out.send(0, event).unwrap();
                }
            })
            .unwrap();
        assert_eq!((report.processed, report.backlog), (7, 1));
        assert_eq!(report.pending, if tick < 2 { 2 } else { 1 });
    }
    assert_eq!(seen, [2]);
    assert_eq!(
        queue.sender().send(u64::MAX, Message(3)),
        Err(ScheduleError::TickOverflow)
    );
}
