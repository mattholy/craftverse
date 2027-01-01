//! Built-in isolation fixture only. No external scripts or browser imports.
use craftverse_engine::{
    mod_host::{Approval, PrivateState, Signal},
    packs::{Active, Package, Profile, resolve},
    schedule::{Event, Scheduler},
};
use std::{collections::BTreeMap, fmt::Write};

#[path = "mod_probe/checkpoint.rs"]
mod checkpoint;

fn replay() -> String {
    let lib = [Package {
        source: "fixture",
        digest: "limits",
        manifest: include_str!("../../../tests/fixtures/packs/bell/manifest.json"),
        files: &[],
    }];
    let roots = BTreeMap::from([("bell".into(), "*".into())]);
    let lock = resolve(&lib, &roots).unwrap();
    let target = &lock.packages[0];
    let grant = Approval {
        package: target,
        capabilities: &["events", "schedule"],
        wasm: &wat::parse_str(include_str!("../tests/fixtures/limits.wat")).unwrap(),
    };
    let mut active = Active::default();
    active
        .restore_authorized(&lib, &lock, &Profile::default(), &[grant])
        .unwrap();
    let mut private = PrivateState::default();
    let mut queue = Scheduler::new(32.try_into().unwrap(), 32);
    let mut trace = String::new();
    for value in 1..=4 {
        let outcome = active.dispatch(
            &Signal {
                target: target.clone(),
                value,
            },
            &mut queue.sender(),
            &mut private,
        );
        let report = queue.step(|_, _| panic!()).unwrap();
        writeln!(trace, "{} {:?} {}", report.tick, outcome, report.pending).unwrap();
    }
    let report = queue
        .step(|event, sender| {
            let Event::Message(signal) = event else {
                panic!()
            };
            active.dispatch(&signal, sender, &mut private).unwrap();
        })
        .unwrap();
    writeln!(
        trace,
        "{} {} {}",
        report.tick, report.processed, report.pending
    )
    .unwrap();
    writeln!(
        trace,
        "restored {}",
        checkpoint::restore(&checkpoint::save(37))
    )
    .unwrap();
    trace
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

    // Test-only exchange buffer, owned by a single worker.
    thread_local! {
        static BUFFER: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn save(value: u8) -> usize {
        let bytes = super::checkpoint::save(value);
        let size = bytes.len();
        BUFFER.set(bytes);
        size
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn buffer(size: usize) -> *mut u8 {
        assert!(size <= 65536);
        BUFFER.with_borrow_mut(|bytes| {
            bytes.resize(size, 0);
            bytes.as_mut_ptr()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn restore() -> u8 {
        BUFFER.with_borrow(|bytes| super::checkpoint::restore(bytes))
    }

    // Exercise a non-responsive host loop separately from guest fuel exhaustion.
    #[unsafe(no_mangle)]
    pub extern "C" fn stall() {
        loop {
            std::hint::black_box(super::replay());
        }
    }
}
