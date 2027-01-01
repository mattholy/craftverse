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
            world: "test:save:save".to_string().try_into().unwrap(),
            instance: "test:world:home".to_string().try_into().unwrap(),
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

use craftverse_engine::streaming::{Budget, Capacity, Radii, Subscriptions, Window, WindowLimits};
fn window(instance: &str) -> Window {
    let mut scope = key(0, Layer::Horizon).scope;
    scope.instance = instance.to_string().try_into().unwrap();
    view()
        .window(
            scope,
            0,
            Radii {
                simulation: Some(0),
                detail: Some(0),
                horizon: Some(0),
            },
            WindowLimits::default(),
        )
        .unwrap()
        .with_meshes()
}

#[test]
fn shared_interest_survives_only_until_the_last_listener_leaves() {
    let mut s = Subscriptions::new(
        Budget {
            entries: 6,
            queued: 2,
            ..Budget::default()
        },
        2,
    );
    s.update(1, Some(window("test:world:a"))).unwrap();
    s.update(2, Some(window("test:world:b"))).unwrap();
    s.update(3, Some(window("test:world:a"))).unwrap();
    assert_eq!(s.active().len(), 2);
    assert_eq!(s.deferred(), 4);
    assert_eq!(
        s.update(1, Some(window("test:world:c"))),
        Err(Capacity::Simulation)
    );
    let mut keys = Vec::new();
    while let Some(t) = s.dispatch() {
        keys.push(t.key().clone());
        assert!(s.finish(t, Box::new([9])));
    }
    assert_eq!(keys.len(), 6);
    s.update(1, None).unwrap();
    for k in &keys {
        assert!(s.get(1, k).is_none());
        assert_eq!(
            s.get(3, k).is_some(),
            k.scope.instance.as_str() == "test:world:a"
        );
        assert_eq!(
            s.get(2, k).is_some(),
            k.scope.instance.as_str() == "test:world:b"
        );
    }
    assert_eq!(s.stats().ready, 6);
    s.update(2, None).unwrap();
    assert_eq!(s.stats().ready, 3);
    s.update(3, None).unwrap();
    assert_eq!(s.stats().reserved_bytes, 0);
}

#[test]
fn repeated_transfers_reject_all_three_stale_payload_types() {
    let mut s = Subscriptions::new(
        Budget {
            entries: 6,
            workers: 6,
            ..Budget::default()
        },
        2,
    );
    for n in 0..64 {
        s.update(1, Some(window("test:world:a"))).unwrap();
        let old: Vec<_> = (0..3).map(|_| s.dispatch().unwrap()).collect();
        s.update(1, Some(window("test:world:b"))).unwrap();
        s.update(1, Some(window("test:world:a"))).unwrap();
        for _ in 0..3 {
            let t = s.dispatch().unwrap();
            assert!(s.finish(t, Box::new([n])));
        }
        for t in old {
            let key = t.key().clone();
            assert!(!s.finish(t, Box::new([-1])));
            assert_eq!(s.get(1, &key), Some([n].as_slice()));
        }
        s.update(1, None).unwrap();
        assert_eq!(s.stats().reserved_bytes, 0);
    }
}

#[test]
fn edits_and_worker_failure_refresh_only_the_changed_dimension() {
    use craftverse_engine::{
        coords::Section,
        world::{Commit, Revision},
    };
    let mut s = Subscriptions::new(
        Budget {
            workers: 8,
            ..Budget::default()
        },
        2,
    );
    let scope = window("test:world:a").scope().clone();
    s.update(1, Some(window("test:world:a"))).unwrap();
    s.update(2, Some(window("test:world:b"))).unwrap();
    let mut old = vec![];
    while let Some(t) = s.dispatch() {
        if t.key().scope == scope {
            old.push(t);
        } else {
            assert!(s.finish(t, Box::new([1])));
        }
    }
    for r in 1..=5 {
        let mut edit = Commit::default();
        edit.affected.insert(Section([0, 0, 0]));
        edit.revisions.insert(
            ChunkPos(0, 0),
            Revision {
                base: r - 1,
                current: r,
            },
        );
        s.edited(&scope, &edit);
    }
    for t in old {
        assert!(!s.finish(t, Box::new([7])));
    }
    let retry = s.dispatch().unwrap();
    s.fail(retry);
    assert_eq!(s.stats().ready, 3);
    while let Some(t) = s.dispatch() {
        assert_eq!(t.key().scope, scope);
        if t.key().layer != Layer::Horizon {
            assert_eq!(t.revision(), 5);
        }
        assert!(s.finish(t, Box::new([5])));
    }
    assert_eq!(s.stats().ready, 6);
}

#[test]
fn a_tiny_queue_preserves_far_demand_when_a_second_player_moves() {
    let mut s = Subscriptions::new(
        Budget {
            queued: 1,
            workers: 1,
            ..Budget::default()
        },
        1,
    );
    let far = view()
        .window(
            key(0, Layer::Horizon).scope,
            0,
            Radii {
                simulation: None,
                detail: Some(1),
                horizon: None,
            },
            WindowLimits::default(),
        )
        .unwrap();
    s.update(1, Some(far)).unwrap();
    for x in 0..90 {
        let near = View {
            center: ChunkPos(x + 10, 0),
            heading: [1, 0],
        }
        .window(
            window("test:world:b").scope().clone(),
            0,
            Radii {
                simulation: None,
                detail: Some(0),
                horizon: None,
            },
            WindowLimits::default(),
        )
        .unwrap();
        s.update(2, Some(near)).unwrap();
        let t = s.dispatch().unwrap();
        assert!(s.finish(t, Box::new([1])));
    }
    assert_eq!(s.stats().ready, 10);
    assert_eq!(s.deferred(), 0);
}

#[test]
fn rejected_replacement_keeps_the_previous_admission() {
    let a = key(0, Layer::Section(0));
    let b = key(1, Layer::Section(0));
    let mut s = Stream::new(Budget {
        queued: 1,
        bytes: 2 * a.layer.bytes(),
        ..Budget::default()
    });
    let p = view().priority(a.pos);
    assert!(s.request(a.clone(), 0, p));
    let t = s.dispatch().unwrap();
    assert!(s.finish(t, Box::new([3])));
    assert!(s.request(b.clone(), 0, p));
    assert!(!s.request(a.clone(), 1, p));
    assert_eq!(s.get(&a), Some([3].as_slice()));
    let t = s.dispatch().unwrap();
    assert!(!s.request(b.clone(), 1, p));
    assert!(s.current(&t));
    s.fail(t);
    assert!(s.request(a.clone(), 1, p));
    assert!(s.request(a.clone(), 2, p));
    assert_eq!(s.dispatch().unwrap().revision(), 2);
}

#[test]
fn full_queue_does_not_lose_a_stationary_subscription_after_an_edit() {
    use craftverse_engine::{
        coords::Section,
        world::{Commit, Revision},
    };
    let center = key(0, Layer::Section(0));
    let make = || {
        view()
            .window(
                center.scope.clone(),
                0,
                Radii {
                    detail: Some(1),
                    simulation: None,
                    horizon: None,
                },
                WindowLimits::default(),
            )
            .unwrap()
    };
    let mut s = Subscriptions::new(
        Budget {
            queued: 1,
            ..Budget::default()
        },
        0,
    );
    s.update(0, Some(make())).unwrap();
    let first = s.dispatch().unwrap();
    assert_eq!(first.key(), &center);
    assert!(s.finish(first, Box::new([0])));
    s.update(0, Some(make())).unwrap();
    assert_eq!(s.stats().queued, 1);
    let mut edit = Commit::default();
    edit.revisions.insert(
        center.pos,
        Revision {
            base: 0,
            current: 1,
        },
    );
    edit.affected.insert(Section([0, 2, 0]));
    s.edited(&center.scope, &edit);
    assert_eq!(s.get(0, &center), None);
    while let Some(t) = s.dispatch() {
        let revision = t.revision() as i32;
        assert!(s.finish(t, Box::new([revision])));
    }
    assert_eq!(s.get(0, &center), Some([1].as_slice()));
    assert_eq!((s.stats().ready, s.deferred()), (9, 0));
}

#[test]
fn dropping_a_ticket_releases_memory_and_cannot_cancel_a_new_dispatch() {
    let k = key(0, Layer::Section(0));
    let mut s = Stream::new(Budget {
        entries: 1,
        ..Budget::default()
    });
    let p = view().priority(k.pos);
    assert!(s.request(k.clone(), 0, p));
    drop(s.dispatch().unwrap());
    assert_eq!((s.stats().running, s.stats().reserved_bytes), (0, 0));
    assert!(s.request(k.clone(), 0, p));
    let stale = s.dispatch().unwrap();
    s.cancel(&k);
    assert!(s.request(k.clone(), 0, p));
    let current = s.dispatch().unwrap();
    drop(stale);
    assert!(s.request(k.clone(), 0, p));
    assert!(s.current(&current));
    assert!(s.finish(current, Box::new([7])));
}

#[test]
fn abandoned_and_failed_jobs_stop_until_explicit_retry_or_new_input() {
    use craftverse_engine::{
        coords::Section,
        streaming::LoadFailure,
        world::{Commit, Revision},
    };
    let win = window("test:world:a");
    let mut s = Subscriptions::new(Budget::default(), 1);
    let scope = win.scope().clone();
    s.update(0, Some(win)).unwrap();
    let first = s.dispatch().unwrap();
    let k = first.key().clone();
    drop(first);
    let mut retries = 0;
    while let Some(t) = s.dispatch() {
        if t.key() == &k {
            retries += 1;
            assert!(retries <= 2);
            s.fail(t);
        } else {
            assert!(s.finish(t, Box::new([1])));
        }
    }
    assert_eq!(retries, 2);
    assert_eq!(s.failures()[&k], LoadFailure::AttemptsExhausted);
    assert_eq!(s.stats().ready, 2);
    s.update(0, Some(window("test:world:a"))).unwrap();
    assert!(s.dispatch().is_none());
    assert!(s.retry(&k));
    assert!(!s.retry(&k));
    let t = s.dispatch().unwrap();
    assert!(!s.finish(t, vec![0; k.layer.bytes() / 4 + 1].into_boxed_slice()));
    assert_eq!(s.failures()[&k], LoadFailure::Oversized);
    assert!(s.dispatch().is_none());
    let mut edit = Commit::default();
    edit.affected.insert(Section([0, 0, 0]));
    edit.revisions.insert(
        ChunkPos(0, 0),
        Revision {
            base: 0,
            current: 1,
        },
    );
    s.edited(&scope, &edit);
    assert!(s.failures().is_empty());
    while let Some(t) = s.dispatch() {
        assert!(s.finish(t, Box::new([3])))
    }
    assert_eq!(s.stats().ready, 3);
    s.update(0, None).unwrap();
    assert_eq!(s.stats().reserved_bytes, 0);
}

#[test]
fn independent_near_mesh_window_fits_and_drains_under_default_budget() {
    let center = ChunkPos(-41, 17);
    let make = || {
        View { center, ..view() }
            .window(
                key(0, Layer::Horizon).scope,
                0,
                Radii::default(),
                WindowLimits::default(),
            )
            .unwrap()
    };
    let w = make().with_meshes();
    let meshes: Vec<_> = w
        .work()
        .keys()
        .filter(|k| matches!(k.layer, Layer::Mesh(_)))
        .collect();
    assert_eq!(meshes.len(), 25);
    assert!(
        meshes
            .iter()
            .all(|k| k.pos.0.abs_diff(center.0) <= 2 && k.pos.1.abs_diff(center.1) <= 2)
    );
    assert_eq!(
        make().with_meshes().with_mesh_radius(0).work().len(),
        make().work().len() + 1
    );
    let expected = w.work().len();
    assert_eq!(expected, 625 + 289 + 25);
    let budget = Budget::default();
    let mut s = Subscriptions::new(budget, 1024);
    s.update(1, Some(w)).unwrap();
    assert_eq!(
        s.update(1, Some(make().with_mesh_radius(12))),
        Err(Capacity::Bytes)
    );
    while let Some(t) = s.dispatch() {
        assert!(s.finish(t, Box::new([1])));
    }
    assert_eq!((s.stats().ready, s.deferred()), (expected, 0));
    assert!(s.stats().reserved_bytes <= budget.bytes);
    s.update(1, None).unwrap();
    assert_eq!(s.stats().reserved_bytes, 0);
}

#[test]
fn mesh_budget_covers_a_fully_unmerged_translucent_section() {
    use craftverse_engine::{
        coords::{Local, Section},
        mesh::section_mesh,
        registry::Registry,
        world::{SectionData, VOLUME, Voxel},
    };
    let ids = Registry::default()
        .palette(&[
            "test:block:a".to_string().try_into().unwrap(),
            "test:block:b".to_string().try_into().unwrap(),
        ])
        .unwrap()
        .1;
    let mut data = SectionData::default();
    for x in 0..16 {
        for y in 0..16 {
            for z in 0..16 {
                data.set(
                    Local::new([x, y, z]).unwrap(),
                    Some(Voxel {
                        id: ids[((x + y + z) % 2) as usize],
                        opaque: false,
                        state: None,
                    }),
                );
            }
        }
    }
    let faces = section_mesh(Section([0; 3]), &data, |_| None);
    assert_eq!(faces.len(), 6 * VOLUME);
    let words = size_of_val(faces.as_slice()).div_ceil(size_of::<i32>());
    assert!(words * 4 > 1024 * 1024);
    let k = key(0, Layer::Mesh(0));
    let mut s = Stream::default();
    for (rev, extra) in [(1, 0), (2, 1)] {
        assert!(s.request(k.clone(), rev, view().priority(k.pos)));
        let t = s.dispatch().unwrap();
        assert_eq!(
            s.finish(t, vec![0; words + extra].into_boxed_slice()),
            extra == 0
        );
    }
    assert_eq!(s.stats().reserved_bytes, 0);
}
