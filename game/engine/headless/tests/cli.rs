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
        &["--benchmark", "extra"],
        &["--ticks", "-1"],
        &["--ticks", "1.5"],
    ] {
        let output = run(args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn failed_load_never_creates_or_overwrites_a_scene() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("craftverse-load-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("test.scene");
    let check = |expected: &str| {
        let result = run(&["--ticks", "1", path.to_str().unwrap()]);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8(result.stderr).unwrap().contains(expected));
    };
    check("SupplyResource");
    assert!(!path.exists());
    for data in ["broken", "track-v1 0 1", "track-v1 4 4"] {
        fs::write(&path, data).unwrap();
        check("RestoreBackup");
        assert_eq!(fs::read_to_string(&path).unwrap(), data);
    }
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn locale_changes_human_diagnostics_only() {
    for (lang, usage, missing) in [
        ("en_US.UTF-8", "Usage", "Resource not found"),
        ("zh-CN", "用法", "找不到资源"),
        ("fr", "用法", "找不到资源"),
    ] {
        let run = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_craftverse-headless"))
                .env("CV_LANG", lang)
                .args(args)
                .output()
                .unwrap()
        };
        assert!(
            String::from_utf8(run(&[]).stderr)
                .unwrap()
                .starts_with(usage)
        );
        let output = run(&["--ticks", "1", "missing-test-fixture.scene"]);
        let diagnostic = String::from_utf8(output.stderr).unwrap();
        assert!(diagnostic.contains(missing) && diagnostic.contains("SupplyResource"));
        let output = run(&["--ticks", "1"]);
        assert_eq!(
            output.stdout,
            b"{\"scene\":\"track-v1\",\"tick\":1,\"position\":4,\"track_length\":16}\n"
        );
    }
}

#[test]
fn benchmark_is_independent_of_locale() {
    let snapshot = |lang: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_craftverse-headless"))
            .env("CV_LANG", lang)
            .arg("--benchmark")
            .output()
            .unwrap();
        assert!(result.status.success());
        assert!(result.stderr.is_empty());
        result.stdout
    };
    let zh = snapshot("zh-CN");
    assert!(String::from_utf8_lossy(&zh).contains("\"revision\":120"));
    assert_eq!(snapshot("en-US"), zh);
    assert_eq!(snapshot("fr"), zh);
}
