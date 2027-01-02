//! Browser-selected JSON is inert data. Only a host-computed digest becomes a
//! filename, and only a separately selected, resolved set can enter a world.
mod external;
pub(super) mod github;
use super::{
    Result,
    game::{Library, Resource},
    write,
};
use craftverse_engine::{
    packs::{Kind, Manifest, Package as Candidate, resolve, validate_effect},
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
pub(crate) const MAX_PLAN_BYTES: usize = 512 * 1024;
type Files = BTreeMap<String, String>;

// Local installs keep the original on-disk map format. The source of a GitHub
// install is covered by the storage checksum, but never by the content lock.
#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Installation {
    Github { github: String, files: Files },
    Local(Files),
}

// Only expose routes understood by the client's public GitHub importer. Parse
// the literal path to reject credentials, escaped separators and dot segments
// before a browser can normalize them away.
fn github_source(url: &str, extension: &str) -> bool {
    if url.len() > 2048 {
        return false;
    }
    let (raw, path) = if let Some(path) = url.strip_prefix("https://github.com/") {
        (false, path)
    } else if let Some(path) = url.strip_prefix("https://raw.githubusercontent.com/") {
        (true, path)
    } else {
        return false;
    };
    let parts = path
        .strip_suffix('/')
        .unwrap_or(path)
        .split('/')
        .collect::<Vec<_>>();
    if parts.iter().any(|part| {
        matches!(*part, "" | "." | "..")
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    }) {
        return false;
    }
    let [_, _, route @ ..] = parts.as_slice() else {
        return false;
    };
    let file = |parts: &[&str]| parts.last().is_some_and(|name| name.ends_with(extension));
    if raw {
        return route.len() >= 2 && file(route);
    }
    match route {
        [] | ["tree", _, ..] | ["releases"] | ["releases", "latest"] | ["releases", "tag", _] => {
            true
        }
        ["blob", _, rest @ ..] => file(rest),
        ["releases", "download", _, name] | ["releases", "latest", "download", name] => {
            name.ends_with(extension)
        }
        _ => false,
    }
}

#[derive(Clone)]
struct Shader {
    manifest: String,
    version: String,
    digest: String,
}

impl Shader {
    fn parse(mut files: Files, version: String) -> Result<Self> {
        #[derive(Serialize)]
        struct Contents<'a> {
            manifest: &'a str,
            effects: &'a str,
        }
        let manifest = files.remove("manifest.json").ok_or(INVALID)?;
        let effects = files.remove("effects.json").ok_or(INVALID)?;
        if !files.is_empty() {
            return Err(INVALID);
        }
        validate_effect(&effects).map_err(|_| INVALID)?;
        let digest = content_digest(&Contents {
            manifest: &manifest,
            effects: &effects,
        })?;
        Ok(Self {
            manifest,
            version,
            digest,
        })
    }
}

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
            // Revision metadata may change. Keep the provider namespace and
            // generation inputs identical, including all material bindings.
            .map(|p| Ok((p.info()?.id, content_digest(&(p.game, p.files))?)))
            .collect::<Result<BTreeSet<_>>>()?;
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
        if package.files.is_empty()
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
        package.digest = content_digest(&package)?;
        Ok(package)
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn content_digest(content: &impl Serialize) -> Result<String> {
    Ok(digest(&serde_json::to_vec(content).map_err(|_| INVALID)?))
}

#[derive(Clone)]
struct Upload {
    entry: external::Entry,
    size: usize,
    revision: String,
    lock: String,
    target: String,
    storage: String,
}

impl external::Entry {
    fn version_text(&self) -> String {
        let [major, minor, patch] = self.version;
        format!("{major}.{minor}.{patch}")
    }

    fn key(&self, target: &str) -> String {
        format!("{target}@{}", self.version_text())
    }
}

impl Upload {
    fn key(&self) -> String {
        self.entry.key(&self.target)
    }
}

// @ is excluded from both namespaces and stable resource identifiers.
// Only panel storage and slot selections use version-qualified keys.
fn bare(key: &str) -> &str {
    key.split_once('@').map_or(key, |(id, _)| id)
}

fn location(root: &Path, id: &str) -> std::path::PathBuf {
    root.join("packs")
        .join(format!("{}.cv1", digest(id.as_bytes())))
}

fn payload(bytes: &[u8]) -> Option<&[u8]> {
    let (checksum, content) = bytes.split_at_checked(64)?;
    (digest(content).as_bytes() == checksum).then_some(content)
}

#[derive(Default, Clone)]
pub(super) struct Packs {
    uploads: BTreeMap<String, Upload>,
    // Only summaries of launcher profiles are retained for event snapshots.
    profiles: BTreeMap<String, Vec<Value>>,
    installed: BTreeMap<String, Package>,
    colors: BTreeMap<String, Resource>,
    shaders: BTreeMap<String, Shader>,
    github: BTreeMap<String, String>,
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
            let external = path.extension().is_some_and(|ext| ext == "cv1");
            if !external && path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            if !entry.file_type().ok()?.is_file()
                || entry.metadata().ok()?.len() > (2 * MAX_BYTES + 64) as u64
            {
                return None;
            }
            let bytes = fs::read(&path).ok()?;
            let raw = if external {
                payload(&bytes)?
            } else {
                if path.file_stem()?.to_str()? != digest(&bytes) {
                    return None;
                }
                &bytes
            };
            let install = serde_json::from_slice(raw).ok()?;
            let key = packs.register(library, install, raw, None).ok()?;
            match (external, key) {
                (true, Some(key)) => {
                    let upload = packs.uploads.get_mut(&key)?;
                    if path == location(root, &upload.entry.id) {
                        // The first V1 release used a single file per ID.
                        upload.storage.clone_from(&upload.entry.id);
                    } else if path != location(root, &key) {
                        return None;
                    }
                }
                (false, None) => (),
                _ => return None,
            }
        }
        Some(packs)
    }

    pub(super) fn install(&mut self, root: &Path, library: &Library, args: &Value) -> Result<()> {
        let files = Files::deserialize(&args["files"]).map_err(|_| INVALID)?;
        let install = if let Some(source) = args.get("github") {
            Installation::Github {
                github: source.as_str().ok_or("github")?.into(),
                files,
            }
        } else {
            Installation::Local(files)
        };
        let bytes = serde_json::to_vec(&install).map_err(|_| INVALID)?;
        self.register(library, install, &bytes, Some(root))
            .map(|_| ())
    }

    // Only small revision handles are sent on SSE, never icons or Markdown.
    pub(super) fn revisions(&self) -> Value {
        json!(
            self.uploads
                .values()
                .map(|u| &u.revision)
                .collect::<Vec<_>>()
        )
    }

    pub(super) fn external_keys(&self) -> Value {
        json!(self.uploads.values().map(Upload::key).collect::<Vec<_>>())
    }

    // Bare identifiers remain valid for launcher content and older clients
    // with exactly one installed choice. Never resolve a selection to latest.
    pub(super) fn pin(&self, kind: &str, key: &str) -> Result<String> {
        if key.contains('@') {
            return Ok(key.into());
        }
        let mut choices = self
            .uploads
            .values()
            .filter(|u| u.entry.kind == kind && u.target == key);
        let Some(choice) = choices.next() else {
            return Ok(key.into());
        };
        if choices.next().is_some() {
            return Err(CONFLICT);
        }
        Ok(choice.key())
    }

    pub(super) fn bindings(
        &self,
        used: impl Fn(&str, &str) -> bool,
    ) -> BTreeMap<String, (&'static str, String)> {
        self.uploads
            .values()
            .filter(|u| used(u.entry.kind, &u.key()))
            .map(|u| (u.entry.id.clone(), (u.entry.kind, u.entry.version_text())))
            .collect()
    }

    pub(super) fn details(&self) -> Value {
        Value::Array(
            self.uploads
                .values()
                .map(|u| {
                    json!({
                        "id":u.entry.id,"kind":u.entry.kind,"revision":u.revision,"target":u.target,
                        "version":u.entry.version_text(),"size":u.size,"info":u.entry.details
                    })
                })
                .collect(),
        )
    }

    fn current(&self, id: &str, revision: &str) -> Result<&Upload> {
        self.uploads
            .values()
            .find(|u| u.entry.id == id && u.revision == revision)
            .ok_or("missing")
    }

    pub(super) fn export(&self, root: &Path, id: &str, revision: &str) -> Result<Value> {
        let upload = self.current(id, revision)?;
        let path = location(root, &upload.storage);
        let meta = fs::symlink_metadata(&path).map_err(|_| "storage")?;
        if !meta.is_file() || meta.len() > (2 * MAX_BYTES + 64) as u64 {
            return Err("storage");
        }
        let bytes = fs::read(path).map_err(|_| "storage")?;
        if !bytes.starts_with(revision.as_bytes()) {
            return Err("storage");
        }
        let install: Installation =
            serde_json::from_slice(payload(&bytes).ok_or("storage")?).map_err(|_| "storage")?;
        Ok(match install {
            Installation::Local(files) | Installation::Github { files, .. } => json!(files),
        })
    }

    pub(super) fn change(
        &mut self,
        root: &Path,
        library: &Library,
        args: &Value,
        used: impl Fn(&str, &str) -> bool,
    ) -> Result<()> {
        let id = args["id"].as_str().ok_or(INVALID)?;
        let old = self.current(id, args["revision"].as_str().ok_or(INVALID)?)?;
        if let Some(files) = args.get("files") {
            let candidate =
                external::normalize(&mut Files::deserialize(files).map_err(|_| INVALID)?)?;
            if candidate.id != id
                || candidate.version <= old.entry.version
                || candidate.kind != old.entry.kind
            {
                return Err(CONFLICT);
            }
            // Installing another version never changes existing slot locks.
            return self.install(root, library, args);
        }
        let key = old.key();
        if used(old.entry.kind, &key) {
            return Err("packageInUse");
        }
        fs::remove_file(location(root, &old.storage)).map_err(|_| "storage")?;
        let old = self.uploads.remove(&old.entry.key(id)).unwrap();
        self.github.remove(&old.lock);
        self.size -= old.size;
        match old.entry.kind {
            "mod" => {
                self.installed.remove(&key);
                self.profiles.remove(&format!("mod-{key}"));
            }
            "shader" => {
                self.shaders.remove(&key);
            }
            _ => {
                self.colors.remove(&key);
            }
        }
        Ok(())
    }

    fn register(
        &mut self,
        library: &Library,
        install: Installation,
        bytes: &[u8],
        target: Option<&Path>,
    ) -> Result<Option<String>> {
        if self.installed.len() + self.colors.len() + self.shaders.len() >= 64
            || self.size + bytes.len() > MAX_LIBRARY
            || bytes.len() > 2 * MAX_BYTES
        {
            return Err("packageLimit");
        }
        let (mut files, source) = match install {
            Installation::Local(files) => (files, None),
            Installation::Github { github, files } if github::target(&github).is_ok() => {
                (files, Some(github))
            }
            // Keep old installs on reopen but do not advertise obsolete links.
            Installation::Github { github, files }
                if target.is_none()
                    && (github_source(&github, ".json") || github_source(&github, ".cvpack")) =>
            {
                (files, None)
            }
            Installation::Github { .. } => return Err("github"),
        };
        if files.len() > 2048 || files.values().map(String::len).sum::<usize>() > MAX_BYTES {
            return Err("packageSize");
        }
        let external = files
            .contains_key("manifest.cv.json")
            .then(|| external::normalize(&mut files))
            .transpose()?;
        if let (Some(url), Some(entry)) = (&source, &external) {
            github::verify(url, entry)?;
        }
        let revision = digest(bytes);
        let persist = || {
            if let Some(root) = target {
                if let Some(entry) = &external {
                    write(
                        &location(root, &entry.key(&entry.id)),
                        &[revision.as_bytes(), bytes].concat(),
                    )
                    .map_err(|_| "storage")?;
                } else {
                    write(&root.join("packs").join(format!("{revision}.json")), bytes)
                        .map_err(|_| "storage")?;
                }
            }
            Ok(())
        };
        if files.iter().any(|(name, data)| {
            name.len() > 256 || !serde_json::from_str::<Value>(data).is_ok_and(|v| v.is_object())
        }) {
            return Err(INVALID);
        }
        // The browser extracts the archive. Only its manifest selects the
        // loader, irrespective of filename or the set of other JSON entries.
        let manifest = match files.get("manifest.json") {
            Some(json) => {
                let info = Manifest::parse(Source {
                    path: "manifest.json",
                    json,
                })
                .map_err(|_| INVALID)?;
                if info.id.len() > 64 {
                    return Err(INVALID);
                }
                Some(info)
            }
            // Legacy local palettes predate manifests. Do not grant this
            // exception to a new install, even if sent directly over the API.
            None if target.is_none() && files.contains_key("resource.json") => None,
            None => return Err(INVALID),
        };
        if let Some(entry) = &external {
            let id = &entry.id;
            if self.uploads.contains_key(&entry.key(id))
                || self
                    .uploads
                    .values()
                    .any(|u| u.entry.id == *id && u.entry.kind != entry.kind)
                || self.installed.contains_key(id)
                || self.shaders.contains_key(id)
                || library.resources.iter().any(|r| r.id.package() == id)
                || self
                    .colors
                    .iter()
                    .any(|(k, r)| !k.contains('@') && r.id.package() == id)
                || self
                    .profiles
                    .iter()
                    .filter(|(key, _)| !key.contains('@'))
                    .any(|(_, pins)| pins.iter().any(|p| p["id"] == *id))
            {
                return Err(CONFLICT);
            }
        } else if let Some(m) = &manifest
            && self.uploads.values().any(|u| u.entry.id == m.id)
        {
            return Err(CONFLICT);
        }
        let key = |target: &str| {
            external
                .as_ref()
                .map_or_else(|| target.to_owned(), |e| e.key(target))
        };
        let mut palette = None;
        let lock = match manifest {
            Some(Manifest {
                kind: Kind::Resource {},
                ..
            })
            | None => {
                let raw = files.get("resource.json").ok_or(INVALID)?;
                let resource: Resource = serde_json::from_str(raw).map_err(|_| INVALID)?;
                if files.len() != 1 + usize::from(manifest.is_some())
                    || !resource.valid()
                    || manifest.is_some_and(|m| {
                        m.id != resource.id.package() || m.version != resource.version
                    })
                {
                    return Err(INVALID);
                }
                let key = key(resource.id.as_str());
                if self.resource(library, &key).is_some() {
                    return Err(CONFLICT);
                }
                let lock = content_digest(&resource)?;
                persist()?;
                palette = Some(resource.id.as_str().to_owned());
                self.colors.insert(key, resource);
                lock
            }
            Some(Manifest {
                kind: Kind::Shader { .. },
                id,
                version,
                ..
            }) => {
                let id = key(&id);
                let shader = Shader::parse(files, version)?;
                if self.shaders.contains_key(&id) {
                    return Err(CONFLICT);
                }
                let lock = shader.digest.clone();
                persist()?;
                self.shaders.insert(id, shader);
                lock
            }
            Some(Manifest {
                kind: Kind::Mod { script: None },
                id,
                ..
            }) => {
                let pack = Package::parse(files)?;
                let id = key(&id);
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
                let lock = pack.digest.clone();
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
                    if let Err(error) = valid.then_some(()).ok_or(INVALID).and_then(|()| persist())
                    {
                        self.installed.remove(&id);
                        return Err(error);
                    }
                }
                if root {
                    self.profiles.insert(profile, vec![pin]);
                }
                lock
            }
            _ => return Err(INVALID),
        };
        if let Some(github) = source {
            self.github.insert(lock.clone(), github);
        }
        self.size += bytes.len();
        Ok(external.map(|entry| {
            let id = entry.key(&entry.id);
            self.uploads.insert(
                id.clone(),
                Upload {
                    storage: id.clone(),
                    target: palette.unwrap_or_else(|| entry.id.clone()),
                    entry,
                    revision,
                    size: bytes.len(),
                    lock,
                },
            );
            id
        }))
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
            let id = bare(id);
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
            if selection
                .roots
                .insert(bare(id).into(), "*".into())
                .is_some()
            {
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

    pub(super) fn requirements(
        &self,
        library: &Library,
        selection: &str,
        resources: &[String],
        shaders: &[String],
    ) -> Result<Value> {
        let selection: Selection = serde_json::from_str(selection).map_err(|_| INVALID)?;
        if selection.packages.len() > 128 || resources.len() > 96 || shaders.len() > 1 {
            return Err("packageLimit");
        }
        let mut packages = Vec::new();
        for pack in &selection.packages {
            let mut pin = pack.pin()?;
            pin["kind"] = json!("mod");
            packages.push(pin);
        }
        // The server paints low priority layers first. The client checks for
        // the first matching override, so advertise the highest priority first.
        let mut visual_ids = BTreeSet::new();
        for key in resources.iter().rev() {
            let resource = self.resource(library, key).ok_or("missing")?;
            if key.contains('@') && !visual_ids.insert(resource.id.package()) {
                return Err(CONFLICT);
            }
            packages.push(json!({
                "kind":"resource","id":resource.id,"version":resource.version,
                "digest":content_digest(resource)?
            }));
        }
        if let Some(id) = shaders.first() {
            let shader = self.shaders.get(id).ok_or("missing")?;
            let id = bare(id);
            if packages.iter().any(|p| p["id"] == id) {
                return Err(CONFLICT);
            }
            // Resolve against exactly this world's manifests. The shader is
            // visual only and must not enter the gameplay roots or save lock.
            let mut roots = selection.roots.clone();
            roots.insert(id.into(), "*".into());
            let mut candidates = selection
                .packages
                .iter()
                .map(|pack| Candidate {
                    source: "manifest.json",
                    digest: &pack.digest,
                    manifest: &pack.manifest,
                    files: &[],
                })
                .collect::<Vec<_>>();
            candidates.push(Candidate {
                source: "manifest.json",
                digest: &shader.digest,
                manifest: &shader.manifest,
                files: &[],
            });
            resolve(&candidates, &roots).map_err(|_| CONFLICT)?;
            packages.push(
                json!({"kind":"shader","id":id,"version":shader.version,"digest":shader.digest}),
            );
        }
        for pin in &mut packages {
            if let Some(github) = self.github.get(pin["digest"].as_str().ok_or(INVALID)?) {
                pin["github"] = json!(github);
            }
        }
        let plan = json!({"root":selection.root, "roots":selection.roots, "packages":packages});
        // Reject oversized plans here, before publishing a world no client
        // can join. The transport checks the same bound before writing.
        if serde_json::to_vec(&plan).map_err(|_| INVALID)?.len() > MAX_PLAN_BYTES {
            return Err("packageSize");
        }
        Ok(plan)
    }

    pub(super) fn shaders(&self) -> Value {
        Value::Array(
            self.shaders
                .iter()
                .map(|(id, shader)| json!({"id":bare(id),"version":shader.version}))
                .collect(),
        )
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

    pub(super) fn resource<'a>(&'a self, library: &'a Library, key: &str) -> Option<&'a Resource> {
        self.colors
            .get(key)
            .or_else(|| library.resources.iter().find(|r| r.id.as_str() == key))
    }

    pub(super) fn resource_key(&self, resource: &Resource) -> String {
        let target = resource.id.as_str();
        let key = format!("{target}@{}", resource.version);
        if self.colors.contains_key(&key) {
            key
        } else {
            target.into()
        }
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
    fn external_pack_revisions_coexist_until_individually_removed() {
        let root = std::env::temp_dir().join(format!("cv-external-{}", getrandom::u64().unwrap()));
        let library: Library = serde_json::from_value(json!({"profiles":{}})).unwrap();
        let mut packs = Packs::open(&root, &library).unwrap();
        let candidate = |version: u32| {
            let manifest = json!({"id":"lamp","version":[1,0,version],"format":1,"icon":"assets/icon.png","short_desc":"Glow","type":["resource"],"resources":["shader"],"config":"ui/config.json"});
            let configuration = json!({"format":1,"fields":[{"key":"brightness","type":"integer","label":{"zh-CN":"辉光","en-US":"Glow"},"target":"bloom.intensity","min":1,"max":99,"default":25}]});
            json!({"manifest.cv.json":manifest.to_string(),"assets/icon.png":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
                "ui/config.json":configuration.to_string(),
                "resources/effects.json":r#"{"passes":[{"op":"bloom","input":"color","output":"glow"}]}"#})
        };
        for (key, bad) in [
            ("ui/config.json", "{}"),
            ("manifest.cv.json", "{}"),
            ("assets/icon.png", "invalid"),
            ("resources/effects.json", "{}"),
            ("ui/other.json", "{}"),
        ] {
            let mut files = candidate(0);
            files[key] = json!(bad);
            assert_eq!(
                packs.install(&root, &library, &json!({"files":files})),
                Err(INVALID)
            );
        }
        packs
            .install(&root, &library, &json!({"files":candidate(1)}))
            .unwrap();
        // Single-version V1 libraries used an ID-only path. Preserve that
        // entry while storing every additional version under its full key.
        fs::rename(location(&root, "lamp@1.0.1"), location(&root, "lamp")).unwrap();
        let mut packs = Packs::open(&root, &library).unwrap();
        let revision = packs.uploads["lamp@1.0.1"].revision.clone();
        let removal = json!({"id":"lamp","revision":revision});
        let mut update = json!({"id":"lamp","revision":revision,"files":candidate(2)});
        let used = |kind: &str, key: &str| kind == "shader" && key == "lamp@1.0.1";
        assert_eq!(
            packs.change(&root, &library, &removal, used),
            Err("packageInUse")
        );
        update["files"]["resources/effects.json"] = json!("{}");
        assert_eq!(
            packs.change(&root, &library, &update, |_, _| false),
            Err(INVALID)
        );
        assert_eq!(
            packs.export(&root, "lamp", &revision).unwrap(),
            candidate(1)
        );
        update["files"] = candidate(2);
        packs.change(&root, &library, &update, used).unwrap();
        assert_eq!(packs.change(&root, &library, &update, used), Err(CONFLICT));
        let mut reopened = Packs::open(&root, &library).unwrap();
        assert_eq!(reopened.uploads.len(), 2);
        assert_eq!(reopened.pin("shader", "lamp"), Err(CONFLICT));
        assert_eq!(
            reopened.export(&root, "lamp", &revision).unwrap(),
            candidate(1)
        );
        reopened
            .change(&root, &library, &removal, |_, _| false)
            .unwrap();
        assert_eq!(
            reopened.change(&root, &library, &removal, |_, _| false),
            Err("missing")
        );
        let id = &reopened.uploads["lamp@1.0.2"].revision;
        assert_eq!(reopened.export(&root, "lamp", id).unwrap(), candidate(2));
        reopened
            .change(
                &root,
                &library,
                &json!({"id":"lamp","revision":id}),
                |_, _| false,
            )
            .unwrap();
        let reopened = Packs::open(&root, &library).unwrap();
        assert!(reopened.uploads.is_empty() && reopened.shaders.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_legacy_resources_may_omit_the_manifest() {
        let root = std::env::temp_dir().join(format!("cv-legacy-{}", getrandom::u64().unwrap()));
        let library: Library = serde_json::from_value(json!({"profiles":{}})).unwrap();
        let mut packs = Packs::open(&root, &library).unwrap();
        let resource = json!({"version":"1.0.0","id":"sky:resource:dawn","colors":{"coast:block:crust":[20,70,128]}});
        let files = json!({"resource.json":resource.to_string()});
        let mut upload = json!({"files":files});
        assert_eq!(packs.install(&root, &library, &upload), Err(INVALID));
        for (kind, id, version) in [
            ("mod", "sky", "1.0.0"),
            ("resource", "other", "1.0.0"),
            ("resource", "sky", "2.0.0"),
        ] {
            let manifest = json!({"format":1,"type":kind,"id":id,"name":"Dawn","version":version});
            upload["files"]["manifest.json"] = json!(manifest.to_string());
            assert_eq!(packs.install(&root, &library, &upload), Err(INVALID));
        }
        assert_eq!(fs::read_dir(root.join("packs")).unwrap().count(), 0);
        let bytes = serde_json::to_vec(&files).unwrap();
        fs::write(
            root.join("packs").join(format!("{}.json", digest(&bytes))),
            bytes,
        )
        .unwrap();
        let packs = Packs::open(&root, &library).unwrap();
        assert_eq!(json!(packs.colors["sky:resource:dawn"]), resource);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn installed_root_and_addon_match_launcher_and_survive_reopen() {
        let root = std::env::temp_dir().join(format!("cv-packs-{}", getrandom::u64().unwrap()));
        let mut library = Library::read(&profile("default")[..]).unwrap();
        let mut packs = Packs::open(&root, &library).unwrap();
        let (coast, standalone) = input("coast");
        let (bay, mut addon) = input("bay");
        addon["github"] = json!("https://github.com/ports/bay");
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
        assert!(packs.installed.is_empty() && packs.github.is_empty());
        assert_eq!(fs::read_dir(root.join("packs")).unwrap().count(), 0);
        packs.install(&root, &library, &addon).unwrap();
        packs.install(&root, &library, &standalone).unwrap();
        assert_eq!(packs.install(&root, &library, &addon), Err(CONFLICT));
        let colors = r#"{"version":"1.0.0","id":"isle:resource:dawn","colors":{"coast:block:ice":[70,32,64],"coast:block:crust":[20,70,128]}}"#;
        let source = "https://github.com/ports/colors";
        let description =
            json!({"format":1,"id":"isle","name":"Dawn","version":"1.0.0","type":"resource"});
        packs
            .install(
                &root,
                &library,
                &json!({"github":source,"files":{"manifest.json":description.to_string(),"resource.json":colors}}),
            )
            .unwrap();
        let shader = json!({
            "github":"https://github.com/ports/dawn/releases/tag/v1.0.0",
            "files":{
                "manifest.json":r#"{"format":1,"id":"dawn","name":"Dawn","version":"1.0.0","type":"shader","graph":"effects.json"}"#,
                "effects.json":r#"{"passes":[{"op":"bloom","input":"color","output":"glow"}]}"#
            }
        });
        let mut bad = shader.clone();
        bad["files"]["scripts/main.wasm"] = json!("{}");
        assert_eq!(packs.install(&root, &library, &bad), Err(INVALID));
        for graph in [
            r#"{"passes":[]}"#,
            r#"{"passes":[{"op":"script","input":"color","output":"glow"}]}"#,
        ] {
            let mut bad = shader.clone();
            bad["files"]["effects.json"] = json!(graph);
            assert_eq!(packs.install(&root, &library, &bad), Err(INVALID));
        }
        for url in [
            "https://github.com/ports/dawn?token=exposed",
            "https://github.com/ports/dawn#track",
            "https://github.com/ports/dawn/tree/main/%2e%2e",
            "https://github.com/ports/dawn/tree/main/..",
            "https://github.com:8443/ports/dawn",
            "https://github.com/ports//dawn",
            "https://github.com.evil.invalid/ports/dawn",
            "https://github.com@evil.invalid/ports/dawn",
            "https://user:password@github.com/ports/dawn",
            "http://github.com/ports/dawn",
            "https://raw.githubusercontent.com/ports/dawn",
            "https://raw.githubusercontent.com/ports/dawn/main/dawn.json",
            "https://github.com/ports/dawn/blob/main/dawn.json",
            "https://github.com/ports/dawn/releases/download/v1/dawn.json",
        ] {
            let mut bad = shader.clone();
            bad["github"] = json!(url);
            assert_eq!(packs.install(&root, &library, &bad), Err("github"));
        }
        packs.install(&root, &library, &shader).unwrap();
        assert_eq!(packs.install(&root, &library, &shader), Err(CONFLICT));
        drop(packs);
        let packs = Packs::open(&root, &library).unwrap();
        assert_eq!(packs.resources(&library).count(), 1);
        assert_eq!(packs.shaders(), json!([{"id":"dawn","version":"1.0.0"}]));
        for (name, mods, expected) in [
            ("mod-coast", vec![], coast),
            ("default", vec!["bay".into()], bay),
        ] {
            let raw = packs.selection(&library, name, &mods).unwrap();
            let package = expected.packages.last().unwrap();
            let plan = packs
                .requirements(
                    &library,
                    &raw,
                    &["isle:resource:dawn".into()],
                    &["dawn".into()],
                )
                .unwrap();
            assert_eq!(plan["root"], expected.root);
            assert_eq!(plan["roots"], json!(expected.roots));
            let pins = plan["packages"].as_array().unwrap();
            let count = expected.packages.len();
            assert_eq!(pins.len(), count + 2);
            assert_eq!(pins[count - 1]["digest"], package.digest);
            assert_eq!(pins[0]["kind"], "mod");
            assert!(pins[0].get("github").is_none());
            if !mods.is_empty() {
                assert_eq!(pins[count - 1]["github"], addon["github"]);
            }
            // SHA-256 of the corresponding JSON.stringify() records in Node.
            assert_eq!(
                pins[count],
                json!({"kind":"resource","id":"isle:resource:dawn","version":"1.0.0","github":source,"digest":"6a93b51e369486898e2c000cde0408bcb39dd8a541d33a95135960d87586dd7c"})
            );
            assert_eq!(
                pins[count + 1],
                json!({"kind":"shader","id":"dawn","version":"1.0.0","github":shader["github"],"digest":"d3a2f24bd256b2b49916ca666c119ba38a27cd530857fb8ddd41aac36c3d5763"})
            );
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
        let oversized = format!("sky:resource:{}", "x".repeat(MAX_PLAN_BYTES));
        let mut large = packs.colors["isle:resource:dawn"].clone();
        large.id = oversized.clone().try_into().unwrap();
        library.resources.push(large);
        assert_eq!(
            packs.requirements(&library, &library.profiles["default"], &[oversized], &[]),
            Err("packageSize")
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
