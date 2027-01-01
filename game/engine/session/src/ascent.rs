//! Full 60 Hz play replay. Only the initial trailhead is positioned by the test.
use super::*;
use std::f32::consts::PI;

fn climb(seed: u64) {
    let mut p = Play::new(seed, true);
    assert!(p.bind_world("local:save:ascent"));
    let g = p.generator;
    let [x, z] = (0..8).find_map(|i| g.range_plan(i, 0)).unwrap().summit;
    let summit = g.column(x, z).height;
    let base = g.column(x + 2900, z).height;
    assert!(summit - base >= 1000);
    for (dx, dz) in [(800, 0), (-800, 0), (0, 800), (0, -800)] {
        assert!(summit - g.column(x + dx, z + dz).height > 200);
    }
    let start = Block([x + 2900, base + 1, z]);
    p.actor.body = p
        .game
        .actor
        .body(p.safe_near(start, [0, 0]).unwrap())
        .unwrap();
    p.rebuild();
    let first = p.eye()[1];
    let mut mined = 0;
    let mut placed = 0;
    let step = p.materials.build[1].0.clone();
    let mut stuck = 0;
    let mut ticks = 0;
    while p.eye()[0] > x as f32 + 0.55 {
        let prev = p.actor.body.origin();
        if ticks & 7 == 0 {
            p.stream();
        }
        p.step(PI, 0., 100., true, false, false);
        ticks += 1;
        let now = p.actor.body.origin();
        if now.0.0[0] == prev.0.0[0] && now.1[0] == prev.1[0] {
            stuck += 1
        } else {
            stuck = 0
        }
        // Use a jump placement at the crest of a blocked jump. Mining
        // straight into a cliff otherwise leaves the walker in a tunnel.
        if stuck >= 15 && (0..=5).contains(&p.velocity.delta()[1]) && !p.grounded {
            let [a, b, c] = now.0.0;
            let down = -PI / 2.;
            if g.column(a - 1, c).height >= b
                && p.pick(PI, down)
                    .is_some_and(|hit| hit.block.0 == [a, b - 2, c])
                && p.request_edit(PI, down, true, step.as_str())
                    .is_some_and(|e| p.commit_edit(&e) == "ok")
            {
                placed += 1;
                stuck = 0;
            }
        }
        if stuck >= 60 && p.grounded {
            // Cut headroom through branches and the far wall of a sunken ruin.
            let cleared = [0., 0.65, -0.35, 1.1, -0.8, 1.54, -1.35, -1.1]
                .into_iter()
                .any(|pitch| {
                    let Some(hit) = p.pick(PI, pitch) else {
                        return false;
                    };
                    let [a, b, c] = hit.block.0;
                    (b > g.column(a, c).height || (b > now.0.0[1] && a.abs_diff(now.0.0[0]) <= 1))
                        && p.request_edit(PI, pitch, false, p.materials.build[0].0.clone().as_str())
                            .is_some_and(|e| p.commit_edit(&e) == "ok")
                });
            if cleared {
                mined += 1;
                stuck = 0
            }
        }
        assert!(
            stuck < 180 && ticks < 180000,
            "seed {seed} stalled at {now:?} after {ticks} placed={placed} mined={mined}"
        );
    }
    for _ in 0..80 {
        p.step(PI, 0., 0., false, false, false);
    }
    let top = p.eye();
    assert!(p.grounded && !p.flying() && top[1] - first >= 1000.);
    assert_eq!(p.actor.body.origin().0.0[1], summit + 1, "seed {seed}");
    let pitch = -0.9;
    let item = p.materials.build[1].0.clone();
    for place in [false, true] {
        let event = p.request_edit(0., pitch, place, item.as_str()).unwrap();
        assert_eq!(p.commit_edit(&event), "ok", "seed {seed}");
    }
    let mut copy = Play::new(seed, true);
    for k in p.take_regions() {
        assert!(copy.restore_region(&k, &p.region(&k).unwrap()));
    }
    assert!(copy.restore_player(&p.player()) && copy.restore_items(&p.items()));
    while copy.stream() {}
    assert_eq!(copy.eye(), top);
    assert_eq!(copy.window.journal, p.window.journal);
    assert_eq!(
        copy.pick(0., pitch).unwrap().block,
        p.pick(0., pitch).unwrap().block
    );
    println!(
        "seed={seed} summit={x},{summit},{z} climb={} ticks={ticks} mined={mined} placed={placed}",
        top[1] - first
    );
}

#[test]
#[ignore = "long full-session replay, run in release mode"]
fn ten_mountain_ascents() {
    std::thread::scope(|scope| {
        for seed in 42..52 {
            scope.spawn(move || climb(seed));
        }
    });
}
