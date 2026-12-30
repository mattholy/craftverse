use craftverse_engine::{Engine, EngineError, Host, Scene, SceneStore, localization::Messages};
use std::{env, fs, path::PathBuf, process::ExitCode};

struct ManualHost;

impl Host for ManualHost {
    type Registration = ();
    fn activate(&mut self) {}
}

struct Track(Option<PathBuf>);

impl SceneStore for Track {
    fn load(&self) -> Result<Scene, EngineError> {
        let data = match &self.0 {
            Some(path) => fs::read_to_string(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    EngineError::MissingResource(path.display().to_string())
                }
                std::io::ErrorKind::InvalidData => EngineError::CorruptWorld("encoding"),
                _ => EngineError::StorageUnavailable(format!("{}: {e}", path.display())),
            })?,
            None => include_str!("../track.scene").to_owned(),
        };
        let mut fields = data.split_whitespace();
        let (Some("track-v1"), Some(length), Some(start), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(EngineError::CorruptWorld("format"));
        };
        Ok(Scene {
            track_length: length
                .parse()
                .map_err(|_| EngineError::CorruptWorld("length"))?,
            start: start
                .parse()
                .map_err(|_| EngineError::CorruptWorld("start"))?,
        })
    }
}

fn diagnostic(messages: &Messages, error: EngineError) -> String {
    let text = match &error {
        EngineError::MissingResource(path) => messages.with_value("missing", path),
        EngineError::DeviceUnavailable(detail) => messages.with_value("device", detail),
        EngineError::StorageUnavailable(detail) => messages.with_value("storage", detail),
        EngineError::CorruptWorld(code) => messages
            .text(match *code {
                "encoding" | "format" | "length" | "start" | "bounds" => code,
                _ => "corrupt",
            })
            .to_owned(),
        EngineError::InvalidTransition => messages.text("transition").to_owned(),
    };
    format!("{text} [{:?}]", error.recovery())
}

fn run(messages: &Messages) -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let usage = messages.text("usage");
    let mode = args.next();
    if mode.as_deref() == Some("--benchmark".as_ref()) {
        if args.next().is_some() {
            return Err(usage.into());
        }
        use craftverse_engine::benchmark::{Courtyard, FRAMES};
        let mut world = Courtyard::default();
        for _ in 0..FRAMES {
            world.advance().map_err(|_| messages.text("transition"))?;
            world.remesh();
        }
        println!("{}", world.receipt());
        return Ok(());
    }
    if mode.as_deref() != Some("--ticks".as_ref()) {
        return Err(usage.into());
    }
    let ticks = args
        .next()
        .and_then(|s| s.to_str()?.parse::<u64>().ok())
        .ok_or(usage)?;
    let track = Track(args.next().map(PathBuf::from));
    if args.next().is_some() {
        return Err(usage.into());
    }

    let mut engine = Engine::new(ManualHost);
    let report = |e| diagnostic(messages, e);
    engine.open(&track).map_err(report)?;
    for _ in 0..ticks {
        engine.step().map_err(report)?;
    }
    let state = engine.snapshot().map_err(report)?;
    engine.destroy();
    println!(
        r#"{{"scene":"track-v1","tick":{},"position":{},"track_length":{}}}"#,
        state.tick, state.position, state.track_length
    );
    Ok(())
}

fn main() -> ExitCode {
    let messages = Messages::from_env(
        "cli",
        include_str!("../../../localization/zh-CN.json"),
        include_str!("../../../localization/en-US.json"),
    );
    match run(&messages) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
