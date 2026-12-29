use craftverse_engine::{Engine, FixedClock, Host, Scene, Snapshot};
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
