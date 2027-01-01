//! Browser-compatible CVWORLD/1 public copies. Field order is part of the
//! checksummed JSON contract in game/client/src/{storage,transfer,importer}.ts.
use crate::checkpoint::{Store, snapshot};
use craftverse_engine::packs::Lock;
use craftverse_session::Play;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::BTreeMap};

const MAX_FRAME: usize = 16 * 1024 * 1024;

#[derive(Serialize)]
struct Save<'a> {
    revision: u32,
    recipe: String,
    lock: String,
    records: BTreeMap<&'a str, String>,
}

#[derive(Serialize)]
struct Manifest<'a> {
    version: u8,
    id: String,
    name: String,
    seed: String,
    mode: &'static str,
    night: bool,
    save: Save<'a>,
}

#[derive(Serialize)]
struct Preview {
    name: String,
    seed: String,
    regions: usize,
    players: usize,
}

#[derive(Serialize)]
struct Pin {
    namespace: String,
    version: String,
    digest: String,
    source: String,
}

#[derive(Serialize)]
struct Envelope {
    format: &'static str,
    mode: &'static str,
    head: String,
    preview: Preview,
    packages: Vec<Pin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checksum: Option<String>,
}

fn digest(value: impl Serialize) -> Option<String> {
    Some(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&value).ok()?)
    ))
}

fn frame(out: &mut Vec<u8>, text: &str) -> Option<()> {
    if text.is_empty() || text.len() > MAX_FRAME {
        return None;
    }
    out.try_reserve(4 + text.len()).ok()?;
    out.extend_from_slice(&(text.len() as u32).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    Some(())
}

fn new_id() -> Option<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).ok()?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = format!("{:032x}", u128::from_be_bytes(bytes));
    Some(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

/// Export the current dedicated creative world, including earlier checkpoints.
/// The browser uses a fresh ID on installation and resolves all the pinned
/// packages locally. No server configuration or package code is embedded.
pub fn world(play: &mut Play, store: &mut Option<Store>, seed: u64) -> Option<Vec<u8>> {
    let store = snapshot(play, store)?;
    let lock = play.package_lock();
    let packages = serde_json::from_str::<Lock>(&lock)
        .ok()?
        .packages
        .into_iter()
        .map(|p| Pin {
            namespace: p.id,
            version: p.version,
            digest: p.digest,
            source: p.source,
        })
        .collect();
    let mut head = Manifest {
        version: 2,
        id: new_id()?,
        name: play.instance().chars().take(48).collect(),
        seed: seed.to_string(),
        mode: "creative",
        night: false,
        save: Save {
            revision: 1,
            recipe: play.recipe(),
            lock,
            records: BTreeMap::new(),
        },
    };
    let mut frames = Vec::new();
    for (key, data) in store.public_records() {
        let text = if key == "simulation" {
            Cow::Owned(play.shared_simulation(data)?)
        } else {
            Cow::Borrowed(data)
        };
        let hash = digest([head.id.as_str(), key, text.as_ref()])?;
        head.save.records.insert(key, hash);
        frames.push(text);
    }
    let mut envelope = Envelope {
        format: "CVWORLD/1",
        mode: "share",
        head: serde_json::to_string(&head).ok()?,
        preview: Preview {
            name: head.name,
            seed: head.seed,
            regions: head
                .save
                .records
                .keys()
                .filter(|key| key.starts_with("surface/"))
                .count(),
            players: 0,
        },
        packages,
        checksum: None,
    };
    envelope.checksum = Some(digest(&envelope)?);
    let mut archive = Vec::new();
    frame(&mut archive, &serde_json::to_string(&envelope).ok()?)?;
    for text in frames {
        frame(&mut archive, &text)?;
    }
    Some(archive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        checkpoint::reload,
        world::{open, tests::profile},
    };
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    fn verify_with_client(archive: &[u8]) {
        // Native CI has Node but no npm dependencies. Use the actual client
        // record parser and hashing code without a Vite/WASM build.
        let mut child = Command::new("node")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
            .args([
                "--input-type=module",
                "-e",
                r#"
              import { registerHooks } from 'node:module'
              import { readFileSync } from 'node:fs'
              import assert from 'node:assert/strict'
              registerHooks({ resolve(id, context, next) {
                return next(id.startsWith('./') && !id.endsWith('.ts') ? id + '.ts' : id, context)
              } })
              const { parseSave, digest, maxBytes } = await import('./game/client/src/storage.ts')
              const { pinned } = await import('./game/client/src/pins.ts')
              const file = readFileSync(0)
              let at = 0
              function read() {
                const size = file.readUInt32BE(at)
                at += 4
                assert(size && size <= maxBytes && at + size <= file.length)
                const bytes = file.subarray(at, at + size)
                at += size
                return bytes.toString()
              }
              const raw = read()
              const { format, mode, head, preview, packages, checksum } = JSON.parse(raw)
              assert.equal(format, 'CVWORLD/1')
              assert.equal(mode, 'share')
              const world = JSON.parse(head)
              const save = parseSave(head, world)
              const regions = Object.keys(save.records).filter(k => k.startsWith('surface/')).length
              assert(regions > 0)
              assert.deepEqual(preview, { name: world.name, seed: world.seed, regions, players: 0 })
              assert.equal(JSON.stringify(packages), JSON.stringify(pinned(save.lock)))
              const body = { format, mode, head, preview, packages }
              assert.equal(checksum, await digest(JSON.stringify(body)))
              assert.equal(raw, JSON.stringify({ ...body, checksum }))
              for (const [key, hash] of Object.entries(save.records)) {
                assert(key.startsWith('surface/') || key === 'simulation')
                assert.equal(await digest(JSON.stringify([world.id, key, read()])), hash)
              }
              assert.equal(at, file.length)
            "#,
            ])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(archive).unwrap();
        assert!(child.wait().unwrap().success());
    }

    #[test]
    fn restart_retains_progress_but_repeated_exports_only_contain_public_data() {
        for name in ["default", "coast"] {
            let bytes = profile(name);
            let init = |seed| open(&bytes[..], seed).unwrap().0;
            let mut play = init(42);
            let actor = "player/private_member";
            assert!(play.admit("temporary", actor, "1", "", true));
            let edit = serde_json::json!({
                "n":1, "tick":0, "scope":play.instance(),
                "action":{"edit":{"target":play.target(0.,-0.48),"place":false,"item":""}}
            });
            assert_eq!(play.order(actor, "1", &edit.to_string()), "ok");
            play.party_tick(true);
            let progress = |play: &mut Play| {
                use serde_json::{Value, json};
                let players: Value = serde_json::from_str(&play.party_records()).unwrap();
                let data: Value = serde_json::from_str(players[actor].as_str().unwrap()).unwrap();
                let body: Value = serde_json::from_str(data["body"].as_str().unwrap()).unwrap();
                // Restoring the actor marks its current tile as visited in the atlas.
                json!([
                    data["backpack"],
                    data["workshop"],
                    body["base"],
                    body["offset"],
                    body["journey"],
                    body["receipts"]
                ])
            };
            let original = progress(&mut play);
            let mut store = None;
            let first = world(&mut play, &mut store, 42).unwrap();
            verify_with_client(&first);
            assert!(!String::from_utf8_lossy(&first).contains(actor));
            assert!(reload(&mut play, &mut store, init(43)).is_none());
            assert_eq!(play.active_session(actor).as_deref(), Some("1"));
            let mut resumed = reload(&mut play, &mut store, init(42)).unwrap();
            assert_eq!(resumed.active_session(actor), None);
            assert_eq!(progress(&mut resumed), original);
            let second = world(&mut resumed, &mut store, 42).unwrap();
            verify_with_client(&second);
            assert_ne!(first, second);
            for (key, data) in store.unwrap().public_records() {
                assert_eq!(resumed.region(key).as_deref(), Some(data));
            }
        }
    }
}
