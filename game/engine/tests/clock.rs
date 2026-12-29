use craftverse_engine::{Engine, FixedClock, Host, Input, QueueError, Scene, Snapshot};
use std::time::Duration;

struct Manual;
impl Host for Manual {
    type Registration = ();
    fn activate(&mut self) {}
}

fn running(clock: FixedClock) -> Engine<Manual> {
    let mut engine = Engine::with_clock(Manual, clock);
    engine
        .initialize(Scene {
            track_length: 16.try_into().unwrap(),
            start: 3,
        })
        .unwrap();
    engine
}

fn replay(hz: u64) -> Vec<Snapshot> {
    let mut engine = running(FixedClock::default());
    for tick in (1..=200).rev() {
        engine
            .enqueue(
                tick,
                1,
                Input {
                    movement: [1, -2],
                    look: [0, 3],
                    dig: tick % 2 == 0,
                    ..Input::default()
                },
            )
            .unwrap();
    }
    let mut previous = Duration::ZERO;
    let mut ticks = Vec::new();
    for frame in 1..=hz * 10 {
        let now = Duration::from_nanos(frame * 1_000_000_000 / hz);
        let steps = engine.advance(now - previous).unwrap().steps;
        assert!(steps <= 1);
        if steps == 1 {
            ticks.push(engine.snapshot().unwrap());
        }
        previous = now;
    }
    ticks
}

#[test]
fn every_tick_matches_across_frame_rates() {
    let reference = replay(30);
    assert_eq!(reference.len(), 200);
    assert_eq!(reference[199].player.position, [200, -400]);
    assert_eq!(reference, replay(60));
    assert_eq!(reference, replay(120));
}

#[test]
fn fractional_periods_keep_their_remainder() {
    let mut engine = running(FixedClock::new(60.try_into().unwrap()));
    for _ in 0..1000 {
        engine.advance(Duration::from_millis(1)).unwrap();
    }
    assert_eq!(engine.snapshot().unwrap().tick, 60);
}

#[test]
fn stall_drops_whole_backlog_and_keeps_fractional_time() {
    let mut engine = running(FixedClock::default());
    let report = engine.advance(Duration::from_millis(60_025)).unwrap();
    assert_eq!(report.steps, 5);
    assert_eq!(report.dropped_ticks, 1195);
    assert_eq!(report.dropped_time, Duration::from_millis(59_750));
    assert_eq!(engine.advance(Duration::ZERO).unwrap().steps, 0);
    assert_eq!(engine.advance(Duration::from_millis(25)).unwrap().steps, 1);
    assert_eq!(engine.snapshot().unwrap().tick, 6);
}

#[test]
fn paused_frames_are_ignored_and_extreme_stalls_stay_bounded() {
    let mut engine = running(FixedClock::default().with_budget(2.try_into().unwrap()));
    engine.pause().unwrap();
    assert!(engine.advance(Duration::MAX).is_err());
    engine.resume().unwrap();
    assert_eq!(engine.advance(Duration::ZERO).unwrap().steps, 0);
    let report = engine.advance(Duration::MAX).unwrap();
    assert_eq!(report.steps, 2);
    assert!(report.dropped_ticks > u128::from(u64::MAX));
    assert_eq!(engine.snapshot().unwrap().tick, 2);
}

#[test]
fn sequence_controls_order_and_duplicate_cannot_replace_original() {
    let mut engine = running(FixedClock::default());
    let first = Input {
        movement: [1, 0],
        look: [2, 3],
        dig: true,
        ..Input::default()
    };
    let last = Input {
        movement: [0, -1],
        look: [1, -1],
        place: true,
        ..Input::default()
    };
    engine.enqueue(1, 2, last).unwrap();
    engine.enqueue(1, 1, first).unwrap();
    assert_eq!(engine.enqueue(1, 2, first), Err(QueueError::Duplicate));
    engine.step().unwrap();
    assert_eq!(engine.enqueue(1, 3, first), Err(QueueError::Expired));
    let player = engine.snapshot().unwrap().player;
    assert_eq!(player.position, [0, -1]);
    assert_eq!(player.view, [3, 2]);
    assert!(player.placing && !player.digging);
    engine.enqueue(2, 1, first).unwrap();
    engine.pause().unwrap();
    assert_eq!(engine.enqueue(2, 2, last), Err(QueueError::Inactive));
    engine.resume().unwrap();
    engine.step().unwrap();
    let after = engine.snapshot().unwrap().player;
    assert_eq!(after.position, player.position);
    assert!(!after.placing && !after.digging);
}

#[test]
fn camera_and_marker_interpolate_without_mutating_the_simulation() {
    let mut engine = running(FixedClock::default());
    assert_eq!(engine.render_snapshot().unwrap().marker_position, 3.0);
    engine
        .enqueue(
            1,
            0,
            Input {
                movement: [-20, 40],
                look: [12, -4],
                ..Input::default()
            },
        )
        .unwrap();
    engine.advance(Duration::from_millis(50)).unwrap();
    let discrete = engine.snapshot().unwrap();
    assert_eq!(discrete.player.position, [-20, 40]);
    for quarter in 0..4 {
        if quarter != 0 {
            engine.advance(Duration::from_micros(12_500)).unwrap();
        }
        let mut frame = engine.render_snapshot().unwrap();
        let alpha = f64::from(quarter) / 4.0;
        assert_eq!(frame.alpha, alpha);
        assert_eq!(frame.camera_position, [-20.0 * alpha, 40.0 * alpha]);
        assert_eq!(frame.camera_view, [12.0 * alpha, -4.0 * alpha]);
        assert_eq!(frame.marker_position, 3.0 + alpha);
        frame.current.position = 0;
        assert_ne!(frame.current, engine.snapshot().unwrap());
        assert_eq!(engine.snapshot().unwrap(), discrete);
    }
    engine.advance(Duration::from_micros(12_500)).unwrap();
    assert_eq!(engine.render_snapshot().unwrap().marker_position, 4.0);
}

#[test]
fn final_pair_survives_catch_up_wrap_and_pause() {
    let mut engine = running(FixedClock::default());
    for _ in 0..10 {
        engine.step().unwrap();
    }
    assert_eq!(engine.render_snapshot().unwrap().marker_position, 13.0);
    engine.advance(Duration::from_millis(175)).unwrap();
    let frame = engine.render_snapshot().unwrap();
    assert_eq!(frame.current.position, 0);
    assert_eq!(frame.marker_position, 15.5);
    engine.pause().unwrap();
    assert_eq!(engine.render_snapshot().unwrap(), frame);
    engine.resume().unwrap();
    engine.advance(Duration::from_millis(50)).unwrap();
    assert_eq!(engine.render_snapshot().unwrap().marker_position, 0.5);
}

#[test]
fn guests_share_tick_numbers_but_not_commands_or_disconnects() {
    let mut engine = running(FixedClock::default());
    let a = engine.connect_guest(1, Default::default()).unwrap();
    let b = engine.connect_guest(2, Default::default()).unwrap();
    let left = Input {
        movement: [-1, 0],
        look: [1, 0],
        dig: true,
        ..Input::default()
    };
    let right = Input {
        movement: [1, 0],
        look: [0, 2],
        place: true,
        ..Input::default()
    };
    engine.enqueue(1, 1, left).unwrap();
    engine.enqueue_guest(a, 1, 1, left).unwrap();
    engine.enqueue_guest(b, 1, 1, right).unwrap();
    assert_eq!(
        engine.enqueue_guest(b, 1, 1, left),
        Err(QueueError::Duplicate)
    );
    engine.clear_inputs();
    engine.step().unwrap();
    assert_eq!(engine.snapshot().unwrap().player, Default::default());
    assert_eq!(engine.guest_player(a).unwrap().position, [-1, 0]);
    assert_eq!(engine.guest_player(b).unwrap().position, [1, 0]);
    assert_eq!(
        engine.enqueue_guest(a, 1, 1, left),
        Err(QueueError::Expired)
    );
    engine.enqueue_guest(a, 2, 1, left).unwrap();
    engine.enqueue_guest(b, 2, 1, right).unwrap();
    engine.enqueue(2, 1, left).unwrap();
    let saved = engine.disconnect_guest(a).unwrap();
    assert!(!saved.digging);
    let replacement = engine.connect_guest(1, saved).unwrap();
    engine.enqueue_guest(replacement, 2, 1, right).unwrap();
    assert_eq!(engine.disconnect_guest(a), Err(QueueError::StaleSession));
    assert_eq!(
        engine.enqueue_guest(a, 2, 2, left),
        Err(QueueError::StaleSession)
    );
    engine.step().unwrap();
    assert_eq!(engine.guest_player(replacement).unwrap().position, [0, 0]);
    assert_eq!(engine.guest_player(b).unwrap().position, [2, 0]);
    assert_eq!(engine.snapshot().unwrap().player.position, [-1, 0]);
}

#[test]
fn replacing_a_session_discards_pending_input_and_pause_clears_all_controls() {
    let mut engine = running(FixedClock::default());
    let old = engine.connect_guest(7, Default::default()).unwrap();
    let held = Input {
        movement: [2, 0],
        dig: true,
        ..Input::default()
    };
    engine.enqueue_guest(old, 1, 1, held).unwrap();
    let new = engine.connect_guest(7, Default::default()).unwrap();
    assert_eq!(engine.guest_player(old), Err(QueueError::StaleSession));
    engine.step().unwrap();
    assert_eq!(engine.guest_player(new).unwrap(), Default::default());
    engine.enqueue_guest(new, 2, 1, held).unwrap();
    engine.enqueue_guest(new, 3, 1, held).unwrap();
    engine.step().unwrap();
    assert!(engine.guest_player(new).unwrap().digging);
    engine.pause().unwrap();
    assert!(!engine.guest_player(new).unwrap().digging);
    assert_eq!(
        engine.enqueue_guest(new, 3, 1, held),
        Err(QueueError::Inactive)
    );
    engine.resume().unwrap();
    engine.step().unwrap();
    assert_eq!(engine.guest_player(new).unwrap().position, [2, 0]);
}
