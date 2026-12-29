//! Same fixture executable on native and wasm32. No production ABI changes.
use craftverse_engine::{Engine, Host, Input, Scene, random::WorldSeed};
use std::{fmt::Write, time::Duration};

struct Manual;
impl Host for Manual {
    type Registration = ();
    fn activate(&mut self) {}
}

fn replay() -> String {
    let seed = WorldSeed(42);
    let mut entity = seed.entity(7);
    let mut terrain = seed.terrain(1, [-1, 3]);
    let mut engine = Engine::new(Manual);
    engine
        .initialize(Scene {
            track_length: 16.try_into().unwrap(),
            start: 3,
        })
        .unwrap();
    let mut output = String::new();
    engine.advance(Duration::from_nanos(16_666_667)).unwrap();
    for tick in 1..=200 {
        let draw = entity.next_u64();
        engine
            .enqueue(
                tick,
                1,
                Input {
                    movement: [(draw % 201) as i16 - 100, -2],
                    look: [3, (tick % 7) as i16 - 3],
                    dig: tick % 3 == 0,
                    place: tick % 5 == 0,
                },
            )
            .unwrap();
        engine.advance(Duration::from_millis(50)).unwrap();
        let frame = engine.render_snapshot().unwrap();
        let state = frame.current;
        let [x, z] = state.player.position;
        let [yaw, pitch] = state.player.view;
        let [cx, cz] = frame.camera_position;
        let [cyaw, cpitch] = frame.camera_view;
        writeln!(
            output,
            "{} {} {x} {z} {yaw} {pitch} {} {} {draw} {} {} {cx} {cz} {cyaw} {cpitch} {}",
            state.tick,
            state.position,
            state.player.digging,
            state.player.placing,
            terrain.next_u64(),
            frame.alpha,
            frame.marker_position
        )
        .unwrap();
    }
    output
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    print!("{}", replay());
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::sync::LazyLock;
    static TRACE: LazyLock<String> = LazyLock::new(super::replay);

    #[unsafe(no_mangle)]
    pub extern "C" fn trace_ptr() -> *const u8 {
        TRACE.as_ptr()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn trace_len() -> usize {
        TRACE.len()
    }
}
