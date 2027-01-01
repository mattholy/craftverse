use craftverse_engine::{
    mod_host::{Approval, Fault, PrivateState, Signal},
    packs::{Active, LoadError, Locked, Package, Profile, resolve},
    schedule::{Event, Scheduler},
};
use std::collections::BTreeMap;

const BELL: &str = include_str!("../../../tests/fixtures/packs/bell/manifest.json");
const WAT: &str = include_str!("../../../tests/fixtures/packs/bell/main.wat");
const CAPS: &[&str] = &["events", "schedule"];

fn package(manifest: &str) -> Package<'_> {
    Package {
        source: "local",
        digest: "fixture",
        manifest,
        files: &[],
    }
}

fn roots(id: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(id.into(), "*".into())])
}

fn load(
    active: &mut Active,
    manifest: &str,
    wat: &str,
    capabilities: &[&str],
) -> Result<Locked, LoadError> {
    let lib = [package(manifest)];
    let roots = roots("bell");
    let lock = resolve(&lib, &roots).unwrap();
    let target = &lock.packages[0];
    let grant = Approval {
        package: target,
        wasm: &wat::parse_str(wat).unwrap(),
        capabilities,
    };
    active.activate_authorized(&lib, &roots, &Profile::default(), &[grant])?;
    Ok(target.clone())
}

fn denied<T>(result: Result<T, LoadError>) {
    assert!(matches!(
        result,
        Err(LoadError::Script {
            fault: Fault::Denied,
            ..
        })
    ));
}

#[test]
fn reject_ambient_access_even_with_timer_approval() {
    let mut active = Active::default();
    for import in [
        r#""wasi_snapshot_preview1" "path_open""#,
        r#""wasi_snapshot_preview1" "sock_send""#,
        r#""env" "fetch""#,
        r#""other" "read""#,
        r#""cv1" "state_get""#,
    ] {
        denied(load(
            &mut active,
            BELL,
            &WAT.replace(r#""cv1" "schedule""#, import),
            CAPS,
        ));
    }
    let no_timer = BELL.replace(r#", "schedule""#, "");
    denied(load(&mut active, &no_timer, WAT, &["events"]));
    denied(load(
        &mut active,
        &BELL.replace("schedule", "network"),
        WAT,
        &["events", "network"],
    ));
    assert!(active.lock().packages.is_empty());
}

#[test]
fn require_fresh_approval_on_capability_or_artifact_change_and_restore() {
    let mut active = Active::default();
    let target = load(&mut active, BELL, WAT, CAPS).unwrap();
    let old = active.lock().clone();
    let wasm = wat::parse_str(WAT).unwrap();
    let profile = Profile::default();
    let lib = [package(BELL)];
    let grant = || Approval {
        package: &target,
        capabilities: CAPS,
        wasm: &wasm,
    };
    denied(active.restore(&lib, &old));
    denied(active.restore_authorized(&lib, &old, &profile, &[grant(), grant()]));
    denied(load(&mut active, BELL, WAT, &["events"]));
    for changed in [
        Package {
            source: "mirror",
            ..lib[0]
        },
        Package {
            digest: "repacked",
            ..lib[0]
        },
        package(&BELL.replace("1.0.0", "1.1.0")),
    ] {
        denied(active.activate_authorized(&[changed], &roots("bell"), &profile, &[grant()]));
    }
    let collection = package(
        r#"{"format":1,"type":"modpack","id":"set","name":"Set","version":"1.0.0","dependencies":{"bell":"*"}}"#,
    );
    denied(active.activate(&[collection, lib[0]], &roots("set")));
    assert_eq!(active.lock(), &old);
    let mut private = PrivateState::default();
    let mut queue = Scheduler::new(1.try_into().unwrap(), 1);
    active
        .dispatch(
            &Signal {
                target: target.clone(),
                value: 2,
            },
            &mut queue.sender(),
            &mut private,
        )
        .unwrap();
    assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 1);
    active
        .restore_authorized(&lib, &old, &profile, &[grant()])
        .unwrap();
    queue
        .step(|event, sender| {
            let Event::Message(signal) = event else {
                panic!()
            };
            assert_eq!(signal.value, 1);
            active.dispatch(&signal, sender, &mut private).unwrap();
        })
        .unwrap();
    load(&mut active, &BELL.replace("1.0.0", "1.1.0"), WAT, CAPS).unwrap();
    let report = queue
        .step(|event, sender| {
            let Event::Message(signal) = event else {
                panic!()
            };
            assert_eq!(
                active.dispatch(&signal, sender, &mut private),
                Err(Fault::Inactive)
            );
        })
        .unwrap();
    assert_eq!(report.processed, 1);
}

const LIMITS: &str = include_str!("fixtures/limits.wat");

#[test]
fn enforce_limits_during_load_and_execution_then_resume() {
    let mut active = Active::default();
    let target = load(&mut active, BELL, LIMITS, CAPS).unwrap();
    for bad in [
        "(memory 17)",
        "(memory 1) (memory 1)",
        "(table 1025 funcref)",
    ] {
        assert!(matches!(
            load(&mut active, BELL, &LIMITS.replace("(memory 1)", bad), CAPS),
            Err(LoadError::Script {
                fault: Fault::InvalidModule,
                ..
            })
        ));
    }
    let mut private = PrivateState::default();
    let mut queue = Scheduler::new(32.try_into().unwrap(), 32);
    for (value, fault) in [
        (1, Fault::FuelLimit),
        (2, Fault::GrowthLimit),
        (3, Fault::CommandLimit),
    ] {
        let signal = Signal {
            target: target.clone(),
            value,
        };
        assert_eq!(
            active.dispatch(&signal, &mut queue.sender(), &mut private),
            Err(fault)
        );
        assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 0);
    }
    active
        .dispatch(
            &Signal { target, value: 4 },
            &mut queue.sender(),
            &mut private,
        )
        .unwrap();
    assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 32);
    let report = queue
        .step(|event, sender| {
            let Event::Message(signal) = event else {
                panic!()
            };
            assert_eq!(signal.value, 0);
            active.dispatch(&signal, sender, &mut private).unwrap();
        })
        .unwrap();
    assert_eq!((report.processed, report.pending), (32, 0));
}

const STATE: &str = include_str!("fixtures/state.wat");
const STATE_CAPS: &[&str] = &["events", "schedule", "state"];

fn read_back(active: &Active, target: &Locked, private: &mut PrivateState) -> u8 {
    let mut queue = Scheduler::new(1.try_into().unwrap(), 1);
    active
        .dispatch(
            &Signal {
                target: target.clone(),
                value: 0,
            },
            &mut queue.sender(),
            private,
        )
        .unwrap();
    assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 1);
    let mut result = None;
    queue
        .step(|event, _| {
            let Event::Message(signal) = event else {
                panic!()
            };
            assert_eq!(signal.target, *target);
            result = Some(signal.value);
        })
        .unwrap();
    result.unwrap()
}

#[test]
fn trap_or_full_queue_publishes_neither_timers_nor_writes() {
    use craftverse_engine::schedule::ScheduleError;
    let mut active = Active::default();
    let manifest = BELL.replace(r#""schedule""#, r#""state","schedule""#);
    denied(load(&mut active, BELL, STATE, CAPS));
    denied(load(&mut active, &manifest, STATE, CAPS));
    let target = load(&mut active, &manifest, STATE, STATE_CAPS).unwrap();
    let mut private = PrivateState::default();
    let mut queue = Scheduler::new(1.try_into().unwrap(), 1);
    let signal = |value| Signal {
        target: target.clone(),
        value,
    };
    active
        .dispatch(&signal(37), &mut queue.sender(), &mut private)
        .unwrap();
    for (value, fault) in [
        (250, Fault::Trap),
        (251, Fault::Queue(ScheduleError::Full)),
        (252, Fault::InvalidSlot),
        (253, Fault::InvalidSlot),
        (254, Fault::InvalidCommand),
        (255, Fault::FuelLimit),
    ] {
        assert_eq!(
            active.dispatch(&signal(value), &mut queue.sender(), &mut private),
            Err(fault)
        );
        assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 0);
        assert_eq!(read_back(&active, &target, &mut private), 37);
    }
    assert_eq!(read_back(&active, &target, &mut PrivateState::default()), 0);
    let upgraded = load(
        &mut active,
        &manifest.replace("1.0.0", "2.0.0"),
        STATE,
        STATE_CAPS,
    )
    .unwrap();
    assert_eq!(
        active.dispatch(
            &Signal {
                target: upgraded,
                value: 0
            },
            &mut queue.sender(),
            &mut private
        ),
        Err(Fault::StateMismatch)
    );
    load(&mut active, &manifest, STATE, STATE_CAPS).unwrap();
    assert_eq!(read_back(&active, &target, &mut private), 37);
}

#[test]
fn identical_modules_have_private_slots_per_package() {
    let bell = BELL.replace(r#""schedule""#, r#""state","schedule""#);
    let other = bell.replace("bell", "other");
    let lib = [package(&bell), package(&other)];
    let mut roots = roots("bell");
    roots.insert("other".into(), "*".into());
    let lock = resolve(&lib, &roots).unwrap();
    let wasm = wat::parse_str(STATE).unwrap();
    let grants: Vec<_> = lock
        .packages
        .iter()
        .map(|package| Approval {
            package,
            wasm: &wasm,
            capabilities: STATE_CAPS,
        })
        .collect();
    let mut active = Active::default();
    denied(active.restore_authorized(&lib, &lock, &Profile::default(), &grants[..1]));
    active
        .restore_authorized(&lib, &lock, &Profile::default(), &grants)
        .unwrap();
    let mut private = PrivateState::default();
    let mut queue = Scheduler::new(1.try_into().unwrap(), 1);
    for (target, value) in lock.packages.iter().zip([42, 87]) {
        assert_eq!(read_back(&active, target, &mut private), 0);
        active
            .dispatch(
                &Signal {
                    target: target.clone(),
                    value,
                },
                &mut queue.sender(),
                &mut private,
            )
            .unwrap();
    }
    for (target, value) in lock.packages.iter().zip([42, 87]) {
        assert_eq!(read_back(&active, target, &mut private), value);
    }
}
