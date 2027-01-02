//! The panel receives the original V1 files. Independently reduce supported
//! declarative packages to the engine's input; never trust a browser projection.
mod localized;
use super::{Files, INVALID, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use localized::{Entries, Localized};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u8,
    id: String,
    default_locale: Option<String>,
    name: Option<Localized>,
    version: [u32; 3],
    #[serde(rename = "type")]
    kinds: Vec<String>,
    icon: String,
    config: Option<String>,
    short_desc: Localized,
    long_desc: Option<Localized>,
    author: Option<String>,
    repo: Option<Value>,
    resources: Option<Vec<String>>,
    permission: Option<Vec<String>>,
    license: Option<String>,
    engine: Option<String>,
    dependencies: Option<Entries>,
    conflicts: Option<Entries>,
}

// Field order must match shared/cvpack/manifest.ts for the multiplayer pin.
#[derive(Serialize)]
struct Runtime<'a> {
    format: u8,
    id: &'a str,
    name: &'a str,
    version: String,
    r#type: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    engine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dependencies: Option<Entries>,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflicts: Option<Entries>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permission: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    graph: Option<&'a str>,
}

pub(super) fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c))
}

// Match the V1 path grammar. A dotted Markdown basename is valid, but
// directories may never contain dots, including traversal components.
fn relative(path: &str, suffix: &str) -> bool {
    let Some(stem) = path.strip_suffix(suffix) else {
        return false;
    };
    let token = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    };
    let mut parts = stem.rsplit('/');
    let filename = parts.next().unwrap_or_default();
    path.len() <= 256 && parts.all(token) && filename.split('.').all(token)
}

fn text(value: &str, limit: usize) -> bool {
    !localized::blank(value)
        && value.chars().count() <= limit
        && !value.contains(['\u{2028}', '\u{2029}'])
        && !value.chars().any(char::is_control)
}

fn icon_header(data: &str) -> bool {
    let Ok(bytes) = STANDARD.decode(data) else {
        return false;
    };
    if !(57..=128 * 1024).contains(&bytes.len())
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
    {
        return false;
    }
    let read = |pos: usize| u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap());
    if !(1..=512).contains(&read(16)) || !(1..=512).contains(&read(20)) {
        return false;
    }
    let mut pos = 8;
    let mut pixels = false;
    while pos + 12 <= bytes.len() {
        let size = read(pos) as usize;
        if size > bytes.len() - pos - 12 {
            return false;
        }
        let end = pos + 8 + size;
        let mut crc = !0_u32;
        for &byte in &bytes[pos + 4..end] {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 0 {
                    crc >> 1
                } else {
                    (crc >> 1) ^ 0xedb88320
                };
            }
        }
        if !crc != read(end) {
            return false;
        }
        match &bytes[pos + 4..pos + 8] {
            b"IHDR" if pos == 8 => (),
            b"IHDR" | b"acTL" => return false,
            b"IDAT" if size > 0 => pixels = true,
            b"IEND" => return pixels && size == 0 && end + 4 == bytes.len(),
            _ => (),
        }
        pos = end + 4;
    }
    false
}

// The client owns the value. Only the bounded bloom slider can be declared
// by a shader and no UI choices enter world settings or the gameplay lock.
fn shader_config(raw: &str) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Config {
        format: u8,
        fields: [Field; 1],
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Field {
        key: String,
        label: Entries,
        target: String,
        r#type: String,
        min: u8,
        max: u8,
        default: u8,
    }
    let Config {
        format,
        fields: [f],
    } = serde_json::from_str(raw).map_err(|_| INVALID)?;
    if format != 1
        || f.key.len() > 48
        || !f.key.starts_with(|c: char| c.is_ascii_lowercase())
        || !f
            .key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        || f.target != "bloom.intensity"
        || f.r#type != "integer"
        || f.default < f.min
        || f.default > f.max
        || f.max > 100
        || f.label.0.len() != 2
        || ["zh-CN", "en-US"]
            .iter()
            .any(|k| !f.label.0.get(*k).is_some_and(|label| text(label, 96)))
    {
        return Err(INVALID);
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct Entry {
    pub kind: &'static str,
    pub id: String,
    pub version: [u32; 3],
    pub details: Value,
}

pub(super) fn normalize(files: &mut Files) -> Result<Entry> {
    let raw = files.remove("manifest.cv.json").ok_or(INVALID)?;
    if raw.encode_utf16().count() > 65536 {
        return Err(INVALID);
    }
    let m: Manifest = serde_json::from_str(&raw).map_err(|_| INVALID)?;
    let default = m.default_locale.as_deref();
    if serde_json::from_str::<Value>(&raw).ok().and_then(|v| {
        v.as_object()
            .map(|obj| obj.iter().any(|(k, v)| v.is_null() && k != "repo"))
    }) != Some(false)
        || m.format != 1
        || !identifier(&m.id)
        || m.version.iter().any(|v| *v > 999_999_999)
        || default.is_some_and(|tag| !localized::locale(tag))
        || m.author.as_deref().is_some_and(|s| !text(s, 128))
        || m.license.as_deref().is_some_and(|s| !text(s, 128))
        || !m.icon.starts_with("assets/")
        || m.icon.matches('.').count() != 1
        || !relative(&m.icon, ".png")
        || files.contains_key("manifest.json")
        || m.permission.as_ref().is_some_and(|ids| {
            ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
                || ids.iter().any(|id| !identifier(id))
        })
    {
        return Err(INVALID);
    }
    files.remove("LICENSE");
    let icon = files
        .remove(&m.icon)
        .filter(|data| icon_header(data))
        .ok_or(INVALID)?;
    let name = m.name.unwrap_or_else(|| Localized::Single(m.id.clone()));
    let runtime_name = name.display(default, 96)?;
    m.short_desc.display(default, 160)?;
    let description = m
        .long_desc
        .map(|paths| paths.markdown(default, files))
        .transpose()?;
    if files.keys().any(|path| path.ends_with(".md")) {
        return Err(INVALID);
    }
    if let Some(path) = &m.config {
        if path != "ui/config.json" || !m.resources.as_ref().is_some_and(|v| v == &["shader"]) {
            return Err(INVALID);
        }
        shader_config(&files.remove(path).ok_or(INVALID)?)?;
    }
    let kind = if m.kinds == ["mod"] && m.resources.is_none() {
        if let Some(tag) = default {
            localized::project(files, tag)?;
        }
        "mod"
    } else if m.kinds == ["resource"] && m.permission.is_none() {
        let (kind, name) = match m.resources.as_deref() {
            Some([item]) if item == "shader" => ("shader", "effects.json"),
            Some([item]) if item == "textures" => ("resource", "resource.json"),
            _ => return Err(INVALID),
        };
        let data = files.remove(&format!("resources/{name}")).ok_or(INVALID)?;
        if !files.is_empty() {
            return Err(INVALID);
        }
        files.insert(name.into(), data);
        kind
    } else {
        return Err(INVALID);
    };
    let [major, minor, patch] = m.version;
    let runtime = Runtime {
        format: 1,
        id: &m.id,
        name: runtime_name,
        version: format!("{major}.{minor}.{patch}"),
        r#type: kind,
        license: m.license,
        engine: m.engine,
        dependencies: m.dependencies,
        conflicts: m.conflicts,
        permission: m.permission,
        graph: (kind == "shader").then_some("effects.json"),
    };
    files.insert(
        "manifest.json".into(),
        serde_json::to_string(&runtime).map_err(|_| INVALID)?,
    );
    let details = json!({
        "default_locale":default.unwrap_or("zh-CN"), "name":name,
        "author":m.author, "short_desc":m.short_desc, "description":description,
        "repo":m.repo.as_ref().and_then(Value::as_str).filter(|url|url.len()<=2048),
        "icon":format!("data:image/png;base64,{icon}")
    });
    Ok(Entry {
        kind,
        id: m.id,
        version: m.version,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_declarations_are_part_of_the_network_manifest() {
        let normalize_permissions = |keys: Value| {
            let source = json!({
                "format":1, "type":["mod"], "id":"tools", "version":[1,2,3],
                "short_desc":"Storage", "icon":"assets/icon.png",
                "permission":keys, "conflicts":{"locked":"*"}
            });
            let mut files = Files::from([
                ("manifest.cv.json".into(), source.to_string()),
                ("assets/icon.png".into(), "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".into())
            ]);
            normalize(&mut files).map(|_| files.remove("manifest.json").unwrap())
        };
        assert_eq!(
            normalize_permissions(json!(["open", "read-2"])).unwrap(),
            r#"{"format":1,"id":"tools","name":"tools","version":"1.2.3","type":"mod","conflicts":{"locked":"*"},"permission":["open","read-2"]}"#
        );
        for bad in [
            json!(["Open"]),
            json!(["open", "open"]),
            json!(["tools:permission:open"]),
            json!(null),
        ] {
            assert_eq!(normalize_permissions(bad), Err(INVALID));
        }
    }
}
