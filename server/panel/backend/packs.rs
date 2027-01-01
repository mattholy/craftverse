//! Browser-selected JSON is inert data. Only a host-computed digest becomes a
//! filename, and only a separately selected, resolved set can enter a world.
use super::{
    Result,
    game::{Library, Resource},
    write,
};
use craftverse_engine::{
    packs::{Kind, Manifest},
    registry::Source,
};
use craftverse_session::Play;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const INVALID: &str = "packageInvalid";
const CONFLICT: &str = "packageConflict";
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_LIBRARY: usize = 64 * 1024 * 1024;
type Files = BTreeMap<String, String>;

// Field order, absent fields and sorted data files must match game/client/library.ts.
// Hash the original JSON file strings, not parsed and re-formatted definitions.
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Package {
    manifest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    game: Option<String>,
    files: Files,
    #[serde(skip_serializing_if = "Option::is_none")]
    creative: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ui: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    actions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sounds: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zh: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    en: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    digest: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    root: String,
    roots: BTreeMap<String, String>,
    packages: Vec<Package>,
}

/// Saved regions contain edits, not a copy of every generated block. Even
/// an unvisited dimension needs the same terrain providers after an edit.
pub(super) fn same_terrain(before: &str, after: &str) -> Result<()> {
    let inputs = |raw: &str| -> Result<_> {
        let selection: Selection = serde_json::from_str(raw).map_err(|_| INVALID)?;
        let terrain = selection
            .packages
            .into_iter()
            .filter(|p| p.files.contains_key("data/worldgen.json"))
            .map(|p| p.digest)
            .collect::<BTreeSet<_>>();
        Ok((selection.root, terrain))
    };
    if inputs(before)? != inputs(after)? {
        return Err("modConflict");
    }
    Ok(())
}

impl Package {
    fn info(&self) -> Result<Manifest> {
        Manifest::parse(Source {
            path: "manifest.json",
            json: &self.manifest,
        })
        .map_err(|_| INVALID)
    }
    fn pin(&self) -> Result<Value> {
        let m = self.info()?;
        Ok(json!({"id": m.id, "version": m.version, "digest":self.digest}))
    }

    fn parse(mut files: Files) -> Result<Self> {
        for (alias, path) in [
            ("world.json", "data/worldgen.json"),
            ("ui.json", "ui/panels.json"),
        ] {
            if let Some(data) = files.remove(alias)
                && files.insert(path.into(), data).is_some()
            {
                return Err(INVALID);
            }
        }
        let mut package = Self {
            manifest: files.remove("manifest.json").ok_or(INVALID)?,
            game: files.remove("game.json"),
            creative: files.remove("ui/creative.json"),
            ui: files.remove("ui/panels.json"),
            actions: files.remove("ui/actions.json"),
            sounds: files.remove("ui/sounds.json"),
            theme: files.remove("ui/theme.json"),
            zh: files.remove("localization/zh-CN.json"),
            en: files.remove("localization/en-US.json"),
            files,
            digest: String::new(),
        };
        let manifest = package.info()?;
        if !matches!(manifest.kind, Kind::Mod { script: None })
            || manifest.id.len() > 60
            || package.files.is_empty()
            || (package.game.is_none()
                && (package.ui.is_some() || package.creative.is_some() || package.theme.is_some()))
            || package.files.keys().any(|path| {
                !matches!(path.as_str(), "data/worldgen.json" | "data/workshop.json")
                    && !path
                        .strip_prefix("data/blocks/")
                        .and_then(|s| s.strip_suffix(".json"))
                        .is_some_and(|s| {
                            !s.is_empty()
                                && s.bytes().all(|c| {
                                    c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'
                                })
                        })
            })
        {
            return Err(INVALID);
        }
        package.digest = digest(&serde_json::to_vec(&package).map_err(|_| INVALID)?);
        Ok(package)
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Default)]
pub(super) struct Packs {
    // Only summaries of launcher profiles are retained for event snapshots.
    profiles: BTreeMap<String, Vec<Value>>,
    installed: BTreeMap<String, Package>,
    colors: BTreeMap<String, Resource>,
    size: usize,
}

impl Packs {
    pub(super) fn open(root: &Path, library: &Library) -> Option<Self> {
        let mut packs = Self::default();
        for (id, raw) in &library.profiles {
            if Play::network_catalog(raw).is_some() {
                let s: Selection = serde_json::from_str(raw).ok()?;
                let pins = s
                    .packages
                    .iter()
                    .map(Package::pin)
                    .collect::<Result<Vec<_>>>()
                    .ok()?;
                packs.profiles.insert(id.clone(), pins);
            }
        }
        let dir = root.join("packs");
        fs::create_dir_all(&dir).ok()?;
        for entry in fs::read_dir(dir).ok()? {
            let entry = entry.ok()?;
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            if !entry.file_type().ok()?.is_file()
                || entry.metadata().ok()?.len() > (2 * MAX_BYTES) as u64
            {
                return None;
            }
            let bytes = fs::read(&path).ok()?;
            if path.file_stem()?.to_str()? != digest(&bytes) {
                return None;
            }
            packs.register(library, &bytes, None).ok()?;
        }
        Some(packs)
    }

    pub(super) fn install(&mut self, root: &Path, library: &Library, args: &Value) -> Result<()> {
        let bytes = serde_json::to_vec(&args["files"]).map_err(|_| INVALID)?;
        let path = root.join("packs").join(format!("{}.json", digest(&bytes)));
        self.register(library, &bytes, Some(&path))
    }

    fn register(&mut self, library: &Library, bytes: &[u8], target: Option<&Path>) -> Result<()> {
        let persist = || {
            if let Some(path) = target {
                write(path, bytes).map_err(|_| "storage")?;
            }
            Ok(())
        };
        if self.installed.len() + self.colors.len() >= 64
            || self.size + bytes.len() > MAX_LIBRARY
            || bytes.len() > 2 * MAX_BYTES
        {
            return Err("packageLimit");
        }
        let files: Files = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        if files.len() > 2048 || files.values().map(String::len).sum::<usize>() > MAX_BYTES {
            return Err("packageSize");
        }
        if files.iter().any(|(name, data)| {
            name.len() > 256 || !serde_json::from_str::<Value>(data).is_ok_and(|v| v.is_object())
        }) {
            return Err(INVALID);
        }
        if let Some(raw) = files.get("resource.json") {
            let resource: Resource = serde_json::from_str(raw).map_err(|_| INVALID)?;
            if files.len() != 1 || !resource.valid() {
                return Err(INVALID);
            }
            if self.resources(library).any(|r| r.id == resource.id) {
                return Err(CONFLICT);
            }
            persist()?;
            self.colors.insert(resource.id.as_str().into(), resource);
        } else {
            let pack = Package::parse(files)?;
            let id = pack.info()?.id;
            let profile = format!("mod-{id}");
            if self.installed.contains_key(&id)
                || library.profiles.contains_key(&profile)
                || self
                    .profiles
                    .values()
                    .flatten()
                    .any(|pin| pin["id"] == id && pin["digest"] != pack.digest)
            {
                return Err(CONFLICT);
            }
            let root = pack.game.is_some();
            let pin = pack.pin()?;
            self.installed.insert(id.clone(), pack);
            // An add-on must be usable with at least one root. The complete
            // chosen combination is validated again at world creation.
            if target.is_some() {
                let valid = if root {
                    self.selection(library, &profile, &[]).is_ok()
                } else {
                    self.profiles.keys().any(|base| {
                        self.selection(library, base, std::slice::from_ref(&id))
                            .is_ok()
                    })
                };
                if let Err(error) = valid.then_some(()).ok_or(INVALID).and_then(|()| persist()) {
                    self.installed.remove(&id);
                    return Err(error);
                }
            }
            if root {
                self.profiles.insert(profile, vec![pin]);
            }
        }
        self.size += bytes.len();
        Ok(())
    }

    pub(super) fn selection(
        &self,
        library: &Library,
        profile: &str,
        mods: &[String],
    ) -> Result<String> {
        let mut selection: Selection = if let Some(raw) = library.profiles.get(profile) {
            serde_json::from_str(raw).map_err(|_| INVALID)?
        } else {
            let id = profile.strip_prefix("mod-").ok_or("missing")?;
            let root = self
                .installed
                .get(id)
                .filter(|pack| pack.game.is_some())
                .ok_or("missing")?;
            Selection {
                root: id.into(),
                roots: BTreeMap::from([(id.into(), "*".into())]),
                packages: vec![root.clone()],
            }
        };
        if mods.len() > 64 || mods.iter().collect::<BTreeSet<_>>().len() != mods.len() {
            return Err(INVALID);
        }
        for id in mods {
            let pack = self
                .installed
                .get(id)
                .filter(|pack| pack.game.is_none())
                .ok_or("missing")?;
            if selection.roots.insert(id.clone(), "*".into()).is_some() {
                return Err(CONFLICT);
            }
            selection.packages.push(pack.clone());
        }
        let bytes = serde_json::to_string(&selection).map_err(|_| INVALID)?;
        if bytes.len() > 16 * 1024 * 1024 || Play::network_catalog(&bytes).is_none() {
            return Err(INVALID);
        }
        Ok(bytes)
    }

    pub(super) fn public_packages(&self) -> Vec<String> {
        self.installed.values().map(|p| p.digest.clone()).collect()
    }

    pub(super) fn profiles(&self, _library: &Library, active: Option<&str>) -> Value {
        let profiles = self.profiles.iter().map(|(id, packages)| {
            json!({"id":id,"active":Some(id.as_str())==active,"packages":packages})
        });
        Value::Array(profiles.collect())
    }

    pub(super) fn mods(&self) -> Value {
        Value::Array(
            self.installed
                .values()
                .filter(|p| p.game.is_none())
                .filter_map(|p| p.pin().ok())
                .collect(),
        )
    }

    pub(super) fn resources<'a>(
        &'a self,
        library: &'a Library,
    ) -> impl Iterator<Item = &'a Resource> {
        library.resources.iter().chain(self.colors.values())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::tests::profile;

    // Real SDK package bytes read by the same launcher that produces the
    // browser catalog. Do not use an installed package's own digest as oracle.
    fn input(name: &str) -> (Selection, Value) {
        let selection: Selection = serde_json::from_slice(&profile(name)).unwrap();
        let pack = selection.packages.last().unwrap();
        let mut files = pack.files.clone();
        files.insert("manifest.json".into(), pack.manifest.clone());
        for (key, file) in [
            ("game.json", &pack.game),
            ("ui/creative.json", &pack.creative),
            ("ui/panels.json", &pack.ui),
            ("ui/theme.json", &pack.theme),
            ("ui/sounds.json", &pack.sounds),
            ("ui/actions.json", &pack.actions),
            ("localization/zh-CN.json", &pack.zh),
            ("localization/en-US.json", &pack.en),
        ] {
            if let Some(text) = file {
                files.insert(key.into(), text.clone());
            }
        }
        (selection, json!({"files": files}))
    }

    #[test]
    fn installed_root_and_addon_match_launcher_and_survive_reopen() {
        let root = std::env::temp_dir().join(format!("cv-packs-{}", getrandom::u64().unwrap()));
        let library = Library::read(&profile("default")[..]).unwrap();
        let mut packs = Packs::open(&root, &library).unwrap();
        let (coast, standalone) = input("coast");
        let (bay, addon) = input("bay");
        for path in [
            "../manifest.json",
            "data/blocks/../../game.json",
            "scripts/main.wasm",
        ] {
            let mut bad = standalone.clone();
            bad["files"][path] = json!("{}");
            assert_eq!(packs.install(&root, &library, &bad), Err(INVALID));
        }
        let mut script = addon.clone();
        let mut manifest: Value =
            serde_json::from_str(script["files"]["manifest.json"].as_str().unwrap()).unwrap();
        manifest["script"] = json!({"entry":"scripts/main.wasm","capabilities":[]});
        script["files"]["manifest.json"] = json!(manifest.to_string());
        assert_eq!(packs.install(&root, &library, &script), Err(INVALID));
        assert_eq!(
            packs.install(&root.join("absent"), &library, &addon),
            Err("storage")
        );
        assert!(packs.public_packages().is_empty());
        assert_eq!(fs::read_dir(root.join("packs")).unwrap().count(), 0);
        packs.install(&root, &library, &addon).unwrap();
        packs.install(&root, &library, &standalone).unwrap();
        assert_eq!(packs.install(&root, &library, &addon), Err(CONFLICT));
        let colors = json!({"id":"isle:resource:dawn","version":"1.0.0","colors":{"coast:block:crust":[20,70,128]}});
        packs
            .install(
                &root,
                &library,
                &json!({"files":{"resource.json":colors.to_string()}}),
            )
            .unwrap();
        drop(packs);
        let packs = Packs::open(&root, &library).unwrap();
        assert_eq!(packs.resources(&library).count(), 1);
        assert_eq!(packs.public_packages().len(), 2);
        for (name, mods, expected) in [
            ("mod-coast", vec![], coast),
            ("default", vec!["bay".into()], bay),
        ] {
            let raw = packs.selection(&library, name, &mods).unwrap();
            let package = expected.packages.last().unwrap();
            assert!(packs.public_packages().contains(&package.digest));
            let (_, actual) = Play::open_host(42, true, &raw).unwrap();
            let expected =
                Play::network_catalog(&serde_json::to_string(&expected).unwrap()).unwrap();
            assert_eq!(actual.as_slice(), expected.as_slice());
        }
        assert!(
            packs
                .selection(&library, "mod-coast", &["bay".into()])
                .is_err()
        );
        let file = fs::read_dir(root.join("packs"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        fs::write(file, b"{}").unwrap();
        assert!(Packs::open(&root, &library).is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
