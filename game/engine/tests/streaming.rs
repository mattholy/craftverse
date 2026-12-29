use craftverse_engine::{
    streaming::{LoadQueue, View},
    world::ChunkPos,
};

fn view() -> View {
    View {
        center: ChunkPos(0, 0),
        heading: [1, 0],
    }
}

#[test]
fn visible_then_near_then_arrival() {
    let mut q = LoadQueue::default();
    let mut v = view();
    for x in [-1, 10, 2, 1] {
        q.offer(x, v.priority(ChunkPos(x, 0)));
    }
    assert_eq!(q.pop(), Some(1));
    assert_eq!(q.pop(), Some(2));
    v.heading = [-1, 0];
    for x in [-1, 10] {
        q.offer(x, v.priority(ChunkPos(x, 0)));
    }
    assert_eq!(q.pop(), Some(-1));
    assert!(q.cancel(&10) && q.is_empty());
    v.center = ChunkPos(i64::MIN, i64::MAX);
    assert!(v.priority(v.center) < v.priority(ChunkPos(i64::MAX, i64::MIN)));
}

#[test]
fn permanent_near_traffic_cannot_starve_a_reprioritized_request() {
    let mut q = LoadQueue::default();
    for n in 1..=8 {
        q.offer(0, view().priority(ChunkPos(-500, n)));
        q.offer(n, view().priority(ChunkPos(1, 0)));
        assert_eq!(q.pop(), Some(if n == 8 { 0 } else { n }));
    }
    assert_eq!(q.len(), 1);
}
