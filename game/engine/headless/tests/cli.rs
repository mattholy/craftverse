use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_craftverse-headless"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn replay_is_byte_stable_and_advances_the_marker() {
    for (ticks, position) in [("0", 3), ("13", 0), ("100", 7)] {
        let result = run(&["--ticks", ticks]);
        assert!(result.status.success());
        assert_eq!(result.stdout, format!("{{\"scene\":\"track-v1\",\"tick\":{ticks},\"position\":{position},\"track_length\":16}}\n").as_bytes());
        let file = run(&["--ticks", ticks, "track.scene"]);
        assert!(file.status.success());
        assert_eq!(file.stdout, result.stdout);
    }
}

#[test]
fn rejects_invalid_tick_counts() {
    for args in [
        &[][..],
        &["--ticks"],
        &["--ticks", "-1"],
        &["--ticks", "1.5"],
    ] {
        let output = run(args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}
