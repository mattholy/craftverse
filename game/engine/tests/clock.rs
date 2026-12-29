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
        let steps = engine.advance(now - previous).unwrap();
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
