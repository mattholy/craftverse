use craftverse_engine::{Engine, EngineError, Host, Scene, SceneStore};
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
                std::io::ErrorKind::InvalidData => {
                    EngineError::CorruptWorld("invalid scene encoding")
                }
                _ => EngineError::StorageUnavailable(format!("{}: {e}", path.display())),
            })?,
            None => include_str!("../track.scene").to_owned(),
        };
        let mut fields = data.split_whitespace();
        let (Some("track-v1"), Some(length), Some(start), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(EngineError::CorruptWorld("invalid track format"));
        };
        Ok(Scene {
            track_length: length
                .parse()
                .map_err(|_| EngineError::CorruptWorld("invalid track length"))?,
            start: start
                .parse()
                .map_err(|_| EngineError::CorruptWorld("invalid start"))?,
        })
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let usage = "usage: craftverse-headless --ticks N [SCENE]";
    if args.next().as_deref() != Some("--ticks".as_ref()) {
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
    engine.open(&track)?;
    for _ in 0..ticks {
        engine.step()?;
    }
    let state = engine.snapshot()?;
    engine.destroy();
    println!(
        r#"{{"scene":"track-v1","tick":{},"position":{},"track_length":{}}}"#,
        state.tick, state.position, state.track_length
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
