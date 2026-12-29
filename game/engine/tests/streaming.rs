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

use craftverse_engine::{
    streaming::{Key, Layer, Stream},
    terrain::dimensions::Scope,
};
fn key(x: i64, layer: Layer) -> Key {
    Key {
        scope: Scope {
            world: "test:save".to_string().try_into().unwrap(),
            instance: "test:home".to_string().try_into().unwrap(),
        },
        pos: ChunkPos(x, 0),
        layer,
    }
}

#[test]
fn return_trips_and_successive_edits_discard_late_results() {
    for layer in [Layer::Section(-1), Layer::Mesh(-1), Layer::Horizon] {
        let mut stream = Stream::default();
        let k = key(0, layer);
        let mut stale = Vec::new();
        for r in [0, 0, 1, 2] {
            stream.request(k.clone(), r, view().priority(k.pos));
            stale.push(stream.dispatch().unwrap());
            if r == 0 {
                stream.cancel(&k);
            }
        }
        stream.request(k.clone(), 3, view().priority(k.pos));
        let latest = stream.dispatch().unwrap();
        assert!(stream.finish(latest, Box::new([3])));
        for ticket in stale.into_iter().rev() {
            assert!(!stream.current(&ticket));
            assert!(!stream.finish(ticket, Box::new([0])));
        }
        assert_eq!(stream.get(&k), Some([3].as_slice()));
    }
}

#[test]
fn edits_invalidate_adjacent_mesh_even_at_unchanged_revision() {
    use craftverse_engine::{
        coords::Section,
        world::{Commit, Revision},
    };
    let mut stream = Stream::default();
    let k = key(1, Layer::Mesh(-1));
    stream.request(k.clone(), 0, view().priority(k.pos));
    let t = stream.dispatch().unwrap();
    let mut edit = Commit::default();
    edit.affected
        .extend([Section([0, -1, 0]), Section([1, -1, 0])]);
    edit.revisions.insert(
        ChunkPos(0, 0),
        Revision {
            base: 0,
            current: 1,
        },
    );
    stream.edited(&k.scope, &edit);
    stream.request(k.clone(), 0, view().priority(k.pos));
    let next = stream.dispatch().unwrap();
    assert!(!stream.finish(t, Box::new([7])));
    assert!(stream.current(&next));
}

#[test]
fn cancellation_cannot_release_live_worker_buffers_early() {
    use craftverse_engine::streaming::Budget;
    let a = key(0, Layer::Section(0));
    let b = key(1, Layer::Section(0));
    let mut s = Stream::new(Budget {
        queued: 1,
        workers: 1,
        entries: 2,
        bytes: a.layer.bytes(),
    });
    let offer = |s: &mut Stream, k: &Key| s.request(k.clone(), 0, view().priority(k.pos));
    assert!(offer(&mut s, &a));
    assert!(!offer(&mut s, &b));
    let t = s.dispatch().unwrap();
    s.cancel(&a);
    assert!(!offer(&mut s, &b));
    assert_eq!(s.stats().running, 1);
    s.fail(t);
    assert!(offer(&mut s, &b));
    let t = s.dispatch().unwrap();
    assert!(!s.finish(t, vec![0; 4097].into_boxed_slice()));
    assert_eq!(s.stats().reserved_bytes, 0);
}

#[test]
fn independent_simulation_detail_and_horizon_limits() {
    use craftverse_engine::streaming::{Radii, WindowError, WindowLimits};
    let scope = key(0, Layer::Horizon).scope;
    let make = |radii| {
        view()
            .window(scope.clone(), -2, radii, WindowLimits::default())
            .unwrap()
    };
    let counts = |radii| {
        let plan = make(radii);
        let tiles = plan
            .work()
            .keys()
            .filter(|k| k.layer == Layer::Horizon)
            .count();
        (plan.active().len(), plan.work().len() - tiles, tiles)
    };
    let base = Radii::default();
    assert_eq!(counts(base), (169, 625, 289));
    assert_eq!(
        counts(Radii {
            simulation: Some(1),
            ..base
        }),
        (9, 625, 289)
    );
    assert_eq!(
        counts(Radii {
            detail: Some(0),
            ..base
        }),
        (169, 1, 289)
    );
    assert_eq!(
        counts(Radii {
            horizon: Some(1024),
            ..base
        }),
        (169, 625, 4225)
    );
    let far = make(Radii {
        simulation: None,
        detail: None,
        ..base
    });
    assert!(far.active().is_empty() && far.work().keys().all(|k| k.layer == Layer::Horizon));
    assert!(far.work().contains_key(&key(-1, Layer::Horizon)));
    let limited = WindowLimits {
        tiles: 100,
        ..WindowLimits::default()
    };
    assert_eq!(
        view().window(scope, 0, base, limited).unwrap_err(),
        WindowError::Horizon
    );
}
