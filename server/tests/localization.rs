use std::{fs, process::Command};

fn localized(lang: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_craftverse-server"));
    command.env("CV_LANG", lang).env("LC_ALL", "en_US.UTF-8");
    command
}

#[test]
fn server_localizes_human_output_without_changing_probe_tokens() {
    let path = std::env::temp_dir().join(format!("craftverse-localization-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    for (lang, label, token) in [
        ("zh-CN", "已创建检测数据", "created"),
        ("en-GB", "Probe data restored", "restored"),
    ] {
        let output = localized(lang).arg("--probe").arg(&path).output().unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(label));
        assert_eq!(text.lines().last(), Some(token));
    }
    let file = path.join("s1-probe.txt");
    fs::write(&file, "broken").unwrap();
    let output = localized("fr-FR")
        .arg("--probe")
        .arg(&path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim(),
        "检测数据无效"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "broken");
    fs::remove_file(file).unwrap();
    fs::remove_dir(path).unwrap();
}

#[test]
fn missing_probe_directory_reports_usage_without_panicking() {
    let output = localized("en-US").arg("--probe").output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("Missing directory")
    );
}
