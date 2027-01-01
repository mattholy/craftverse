use craftverse_session::Play;
use std::io::Read;

/// Only the local launcher supplies the selected library. Never read package bytes from peers.
pub fn open(input: impl Read, seed: u64) -> Option<(Play, [u8; 66])> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut selection = String::new();
    input.take(LIMIT + 1).read_to_string(&mut selection).ok()?;
    if selection.len() as u64 > LIMIT {
        return None;
    }
    let (mut play, catalog) = Play::open_host(seed, true, &selection)?;
    play.bind_world("local:temporary")
        .then_some((play, catalog))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn profile(name: &str) -> Vec<u8> {
        let result = Command::new("node")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
            .args(["--input-type=module", "-e", r#"
                import { library } from './game/client/library.ts'
                process.stdout.write(JSON.stringify(library(process.cwd(),'tests/fixtures/games.json')[process.argv[1]]))
            "#, name])
            .output().unwrap();
        assert!(result.status.success());
        result.stdout
    }

    #[test]
    fn shared_authority() {
        for name in ["default", "bay", "coast"] {
            let bytes = profile(name);
            let (mut play, catalog) = open(&bytes[..], 42).unwrap();
            assert_eq!(
                Play::network_catalog(std::str::from_utf8(&bytes).unwrap()).unwrap(),
                catalog
            );
            assert_eq!(
                play.command(play.epoch(), r#"{"quick":["backpack",9999]}"#),
                "rejected"
            );
            let edit = play.request_edit(0., -0.48, false, "").unwrap();
            assert_eq!(play.commit_edit(&edit), "ok");
            assert_eq!(play.commit_edit(&edit), "stale");
            if name == "coast" {
                assert!(play.instance().starts_with("coast:"));
                assert!(!play.package_lock().contains("craftverse"));
            }
        }
        assert!(open(&profile("missing")[..], 42).is_none());
        assert!(open(&b"null"[..], 42).is_none());
    }
}
