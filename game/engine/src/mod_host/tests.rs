use super::*;
const BELL: &str = include_str!("../../../../tests/fixtures/packs/bell/main.wat");

fn compile(source: &str) -> Result<Program, Fault> {
    Program::compile(&wat::parse_str(source).unwrap(), &["events", "schedule"])
}

#[test]
fn event_arguments_and_checked_timers() {
    let bell = compile(BELL).unwrap();
    assert_eq!(bell.signal(0, 8, &mut Slots::default()), Ok(vec![(1, 7)]));
    assert_eq!(bell.signal(1, 0, &mut Slots::default()), Ok(vec![]));
    let tick = compile(&BELL.replace(
        "(then (call $schedule (i32.const 1)",
        "(then (call $schedule (i32.wrap_i64 (local.get $tick))",
    ))
    .unwrap();
    assert_eq!(
        tick.signal(1200, 1, &mut Slots::default()),
        Ok(vec![(1200, 0)])
    );
    for delay in [0, 1201, u64::MAX] {
        assert_eq!(
            tick.signal(delay, 1, &mut Slots::default()),
            Err(Fault::InvalidCommand)
        );
    }
    let overflow = compile(&BELL.replace("i32.sub", "i32.add")).unwrap();
    assert_eq!(
        overflow.signal(0, 255, &mut Slots::default()),
        Err(Fault::InvalidCommand)
    );
}

#[test]
fn reject_unknown_or_ambiguous_abi_before_execution() {
    for bad in [
        BELL.replace("i32 (i32.const 1)", "i32 (i32.const 2)"),
        BELL.replace("i32 (i32.const 1)", "(mut i32) (i32.const 1)"),
        BELL.replace("on_signal", "other"),
        BELL.replace("$tick i64", "$tick i32"),
        BELL.replace("(module", "(module (start $init)")
            .replace("(global", "(func $init unreachable) (global"),
    ] {
        assert!(matches!(compile(&bad), Err(Fault::Abi)));
    }
    assert!(matches!(
        Program::compile(b"bad", &[]),
        Err(Fault::InvalidModule)
    ));
}

#[test]
fn reject_oversized_binary_before_decoding() {
    assert!(matches!(
        Program::compile(&vec![0; MODULE_BYTES + 1], &[]),
        Err(Fault::ModuleLimit)
    ));
}

#[test]
fn saved_slots_require_a_unique_matching_extension() {
    use crate::save::Extension;
    let package = Locked {
        id: "bell".into(),
        version: "1.0.0".into(),
        digest: "fixture".into(),
        source: "local".into(),
        gameplay: true,
    };
    let installed = [
        Extension {
            namespace: package.id.clone(),
            version: package.version.clone(),
            digest: package.digest.clone(),
        },
        Extension {
            namespace: "other".into(),
            version: "1.0.0".into(),
            digest: "fixture".into(),
        },
    ];
    let mut state = PrivateState::default();
    state.publish(&package, [i64::MAX; 16]);
    assert!(state.valid(&installed));
    assert!(!state.valid(&installed[1..]));
    let mut records = serde_json::to_value(&state).unwrap();
    let record = records[0].clone();
    records.as_array_mut().unwrap().push(record);
    let duplicate: PrivateState = serde_json::from_value(records).unwrap();
    assert!(!duplicate.valid(&installed));
    let mut wrong = installed;
    wrong[0].digest = "replaced".into();
    assert!(!state.valid(&wrong));
}
