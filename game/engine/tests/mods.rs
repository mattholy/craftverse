use craftverse_engine::{
    mod_host::{Approval, Fault, Signal},
    packs::{Active, LoadError, Locked, Package, Profile, resolve},
    schedule::{Event, Scheduler},
};
use std::collections::BTreeMap;

const BELL: &str = include_str!("../../../mod_sdk/examples/bell/manifest.json");
const WAT: &str = include_str!("../../../mod_sdk/examples/bell/main.wat");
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
    let mut queue = Scheduler::new(1.try_into().unwrap(), 1);
    active
        .dispatch(
            &Signal {
                target: target.clone(),
                value: 2,
            },
            &mut queue.sender(),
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
            active.dispatch(&signal, sender).unwrap();
        })
        .unwrap();
    load(&mut active, &BELL.replace("1.0.0", "1.1.0"), WAT, CAPS).unwrap();
    let report = queue
        .step(|event, sender| {
            let Event::Message(signal) = event else {
                panic!()
            };
            assert_eq!(active.dispatch(&signal, sender), Err(Fault::Inactive));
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
        assert_eq!(active.dispatch(&signal, &mut queue.sender()), Err(fault));
        assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 0);
    }
    active
        .dispatch(&Signal { target, value: 4 }, &mut queue.sender())
        .unwrap();
    assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 32);
    let report = queue
        .step(|event, sender| {
            let Event::Message(signal) = event else {
                panic!()
            };
            assert_eq!(signal.value, 0);
            active.dispatch(&signal, sender).unwrap();
        })
        .unwrap();
    assert_eq!((report.processed, report.pending), (32, 0));
}
