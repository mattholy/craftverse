//! Bounded host notifications for successful changes to a world's package
//! set. No script loading, grants, or writes to the package are implied.
use super::{Packs, Slot};
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Events {
    sequence: u64,
    recent: VecDeque<Value>,
}

impl Events {
    pub(super) fn snapshot(&self) -> Value {
        json!(self.recent)
    }

    pub(super) fn committed(
        &mut self,
        world: &str,
        packs: &Packs,
        before: Option<&Slot>,
        after: Option<&Slot>,
    ) {
        let selected = |slot: Option<&Slot>| {
            packs.bindings(|kind, key| slot.is_some_and(|s| s.uses(kind, key)))
        };
        let old = selected(before);
        let new = selected(after);
        let mut notify =
            |event: &str, id: &str, (kind, version): &(&str, String), previous: Option<&String>| {
                self.sequence += 1;
                let mut record = json!({
                    "sequence": self.sequence, "event": event, "world": world,
                    "kind":kind, "id":id, "version":version
                });
                if let Some(previous) = previous {
                    record["previous"] = json!(previous);
                }
                if self.recent.len() == 256 {
                    self.recent.pop_front();
                }
                self.recent.push_back(record);
            };
        for (id, pin) in &old {
            if !new.contains_key(id) {
                notify("on_uninstall", id, pin, None);
            }
        }
        for (id, pin) in &new {
            match old.get(id) {
                None => notify("on_init", id, pin, None),
                Some(previous) if previous != pin => {
                    notify("on_update", id, pin, Some(&previous.1))
                }
                _ => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Game, Library};
    use crate::world::tests::profile;
    use serde_json::{Value, json};
    use std::fs;

    fn files(id: &str, patch: u8, mut contents: Value) -> Value {
        let mut manifest = json!({
            "format": 1, "id": id, "version":[1,0,patch], "type":["resource"],
            "icon":"assets/logo.png", "short_desc":"Fixture"
        });
        match id {
            "bay" => {
                manifest["type"] = json!(["mod"]);
                manifest["dependencies"] = json!({"craftverse":"*"});
            }
            "lamp" => manifest["resources"] = json!(["shader"]),
            _ => manifest["resources"] = json!(["textures"]),
        }
        contents["manifest.cv.json"] = json!(manifest.to_string());
        contents["assets/logo.png"] = json!(
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
        );
        json!({"files":contents})
    }

    #[tokio::test]
    async fn only_committed_world_differences_notify_and_reopen_the_exact_versions() {
        let dir = std::env::temp_dir().join(format!("cv-bound-{}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let base = profile("default");
        let open = || {
            Game::new(
                Library::read(&base[..]).unwrap(),
                42,
                [1; 32],
                String::new(),
                dir.clone(),
            )
            .unwrap()
        };
        let mut game = open();
        let source: Value = serde_json::from_slice(&profile("bay")).unwrap();
        let install = |game: &mut Game, patch: u8| {
            game.install(&files("bay", patch, source["packages"][1]["files"].clone()))
                .unwrap();
            let colors = json!({"id":"sky:resource:day","version":format!("1.0.{patch}"),
                "colors":{"craftverse:block:stone":[1,2,patch]}});
            game.install(&files(
                "sky",
                patch,
                json!({"resources/resource.json":colors.to_string()}),
            ))
            .unwrap();
            let lamp = json!({"passes":[{"op":"bloom","input":"color","output":"glow"}]});
            game.install(&files(
                "lamp",
                patch,
                json!({"resources/effects.json":lamp.to_string()}),
            ))
            .unwrap();
        };
        install(&mut game, 1);
        let initial = json!({"name":"Harbor","profile":"default","seed":"42","mods":["bay"],
            "shaders":["lamp"],"resources":["sky:resource:day"]});
        let id = game.create(&initial, false).unwrap();
        let previous = game.slot(&id).unwrap().info();
        assert_eq!(previous["mods"], json!(["bay@1.0.1"]));
        assert_eq!(previous["resources"], json!(["sky:resource:day@1.0.1"]));
        assert_eq!(previous["shaders"], json!(["lamp@1.0.1"]));
        let initialized = game.lifecycle.snapshot();
        assert_eq!(initialized.as_array().unwrap().len(), 3);
        assert!(
            initialized
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["event"] == "on_init" && e["world"] == id)
        );
        install(&mut game, 2);
        assert_eq!(game.lifecycle.snapshot(), initialized);
        assert_eq!(game.status()["externalKeys"].as_array().unwrap().len(), 6);
        assert_eq!(game.create(&initial, false), Err("packageConflict"));
        let mut edit = json!({"name":"Pier","id":id,"profile":"default","previous":previous,
            "mods":["bay@1.0.2"],"resources":["sky:resource:day@1.0.2"],"shaders":["lamp@1.0.2"]});
        game.activate(&id, false).unwrap();
        let before = game.requirements().unwrap();
        assert_eq!(before["packages"][1]["version"], "1.0.1");
        assert_eq!(game.edit(&id, &edit), Err("modsLocked"));
        game.stop(&id).unwrap();
        for (field, bad) in [
            ("mods", json!(["bay@1.0.1", "bay@1.0.2"])),
            (
                "resources",
                json!(["sky:resource:day@1.0.1", "sky:resource:day@1.0.2"]),
            ),
            ("shaders", json!(["lamp@1.0.3"])),
        ] {
            let mut invalid = edit.clone();
            invalid[field] = bad;
            assert!(game.edit(&id, &invalid).is_err());
            assert_eq!(game.slot(&id).unwrap().info(), previous);
            assert_eq!(game.lifecycle.snapshot(), initialized);
        }
        game.edit(&id, &edit).unwrap();
        let updated = game.lifecycle.snapshot();
        assert_eq!(updated.as_array().unwrap().len(), 6);
        assert!(
            updated.as_array().unwrap()[3..]
                .iter()
                .all(|e| e["event"] == "on_update"
                    && e["previous"] == "1.0.1"
                    && e["version"] == "1.0.2")
        );
        assert_eq!(game.edit(&id, &edit), Err("worldChanged"));
        edit["name"] = json!("Island");
        edit["previous"] = game.slot(&id).unwrap().info();
        game.edit(&id, &edit).unwrap();
        assert_eq!(game.lifecycle.snapshot(), updated);
        drop(game);
        let mut game = open();
        game.activate(&id, false).unwrap();
        assert_eq!(game.lifecycle.snapshot(), json!([]));
        let pins = game.requirements().unwrap()["packages"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(pins.len(), 4);
        assert!(
            pins.iter()
                .skip(1)
                .all(|p| p["version"] == "1.0.2" && !p["id"].as_str().unwrap().contains('@'))
        );
        game.stop(&id).unwrap();
        edit["previous"] = game.slot(&id).unwrap().info();
        for field in ["mods", "resources", "shaders"] {
            edit[field] = json!([]);
        }
        game.edit(&id, &edit).unwrap();
        let removed = game.lifecycle.snapshot();
        assert_eq!(removed.as_array().unwrap().len(), 3);
        assert!(
            removed
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["event"] == "on_uninstall" && e["version"] == "1.0.2")
        );
        drop(game);
        fs::remove_dir_all(dir).unwrap();
    }
}
