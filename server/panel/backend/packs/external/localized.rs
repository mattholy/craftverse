//! Display strings stay multilingual. Only the declared default name
//! contributes to the network manifest and the gameplay digest.
use super::{Files, INVALID, Result, relative, text};
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, de};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

pub(super) fn locale(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    let mut region = parts.next();
    if let Some(script) = region.filter(|s| s.len() == 4) {
        if !script.as_bytes()[0].is_ascii_uppercase()
            || !script.as_bytes()[1..].iter().all(u8::is_ascii_lowercase)
        {
            return false;
        }
        region = parts.next();
    }
    parts.next().is_none()
        && region.is_none_or(|r| match r.len() {
            2 => r.bytes().all(|b| b.is_ascii_uppercase()),
            3 => r.bytes().all(|b| b.is_ascii_digit()),
            _ => false,
        })
}

// Reject duplicates before a map can overwrite them, including different JSON
// spellings of the same key. Retain order for dependencies and conflicts.
#[derive(Serialize)]
#[serde(transparent)]
pub(super) struct Entries(pub IndexMap<String, String>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = Entries;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("string dictionary")
            }
            fn visit_map<A: de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Entries, A::Error> {
                let mut entries = IndexMap::new();
                while let Some((key, value)) = map.next_entry()? {
                    if entries.insert(key, value).is_some() {
                        return Err(de::Error::custom("duplicate key"));
                    }
                }
                Ok(Entries(entries))
            }
        }
        d.deserialize_map(Visitor)
    }
}

// The runtime consumes a fixed pair of catalogs. Derive both from the same
// authored files on every host, independently of the current panel locale.
pub(super) fn project(files: &mut Files, default: &str) -> Result<()> {
    const PREFIX: &str = "localization/";
    let mut tables = BTreeMap::new();
    for (path, raw) in files.iter() {
        let Some(file) = path.strip_prefix(PREFIX) else {
            continue;
        };
        let tag = file
            .strip_suffix(".json")
            .filter(|s| locale(s))
            .ok_or(INVALID)?;
        let Entries(table) = serde_json::from_str(raw).map_err(|_| INVALID)?;
        if table.len() > 2048
            || table.iter().any(|(key, value)| {
                key.len() > 48
                    || !key.starts_with(|c: char| c.is_ascii_lowercase())
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                    || blank(value)
                    || value.encode_utf16().count() > 256
            })
        {
            return Err(INVALID);
        }
        tables.insert(tag.to_owned(), table);
    }
    if tables.is_empty() {
        return Ok(());
    }
    let base = tables.get(default).ok_or(INVALID)?;
    if tables
        .values()
        .any(|t| t.keys().any(|k| !base.contains_key(k)))
    {
        return Err(INVALID);
    }
    files.retain(|path, _| !path.starts_with(PREFIX));
    for (host, language) in [("zh-CN", "zh"), ("en-US", "en")] {
        let exact = tables.get(host);
        let general = tables.get(language);
        let projected = base
            .iter()
            .map(|(key, fallback)| {
                let value = exact
                    .and_then(|t| t.get(key))
                    .or_else(|| general.and_then(|t| t.get(key)))
                    .unwrap_or(fallback);
                (key, value)
            })
            .collect::<BTreeMap<_, _>>();
        files.insert(
            format!("{PREFIX}{host}.json"),
            serde_json::to_string(&projected).map_err(|_| INVALID)?,
        );
    }
    Ok(())
}

// ECMAScript trim includes the byte order mark and excludes NEXT LINE.
pub(super) fn blank(value: &str) -> bool {
    value
        .chars()
        .all(|c| c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace()))
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum Localized {
    Single(String),
    Translations(Entries),
}

impl Localized {
    fn validate(&self, default: Option<&str>, check: impl Fn(&str) -> bool) -> Result<&str> {
        match self {
            Self::Single(s) if check(s) => Ok(s),
            Self::Translations(Entries(map)) if map.iter().all(|(k, v)| locale(k) && check(v)) => {
                map.get(default.ok_or(INVALID)?)
                    .map(String::as_str)
                    .ok_or(INVALID)
            }
            _ => Err(INVALID),
        }
    }

    pub(super) fn display(&self, default: Option<&str>, limit: usize) -> Result<&str> {
        self.validate(default, |value| text(value, limit))
    }

    pub(super) fn markdown(mut self, default: Option<&str>, files: &mut Files) -> Result<Self> {
        self.validate(default, |path| relative(path, ".md"))?;
        let mut used = BTreeSet::new();
        let mut remaining = 512 * 1024_usize;
        let mut load = |path: &mut String| -> Result<()> {
            let body = files
                .get(path)
                .filter(|s| s.len() <= 128 * 1024 && !blank(s))
                .ok_or(INVALID)?;
            // Count the actual expansion in the panel response. Several
            // languages may deliberately point to the same document.
            remaining = remaining.checked_sub(body.len()).ok_or(INVALID)?;
            used.insert(std::mem::replace(path, body.clone()));
            Ok(())
        };
        match &mut self {
            Self::Single(path) => load(path)?,
            Self::Translations(Entries(map)) => map.values_mut().try_for_each(load)?,
        }
        for path in used {
            files.remove(&path);
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::super::normalize;
    use super::*;
    use serde_json::{Value, json};

    fn source(overrides: Value) -> Files {
        let mut manifest = json!({
            "format":1, "id":"coast", "type":["resource"], "resources":["shader"],
            "version":[1,2,3], "short_desc":"A light", "icon":"assets/icon.png"
        });
        manifest
            .as_object_mut()
            .unwrap()
            .extend(overrides.as_object().unwrap().clone());
        Files::from([
            ("manifest.cv.json".into(), manifest.to_string()),
            ("assets/icon.png".into(), "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".into()),
            ("resources/effects.json".into(), r#"{"passes":[{"op":"bloom","input":"color","output":"glow"}]}"#.into())
        ])
    }

    fn data_mod(default: Option<&str>) -> Files {
        let mut files = source(json!({}));
        let mut manifest = json!({"format":1, "id":"coast", "type":["mod"],"version":[1,2,3],
            "short_desc":"Light", "icon":"assets/icon.png"});
        if let Some(tag) = default {
            manifest["default_locale"] = json!(tag);
        }
        files.insert("manifest.cv.json".into(), manifest.to_string());
        files.remove("resources/effects.json");
        files.insert("data/blocks/lamp.json".into(), "{}".into());
        files
    }

    #[test]
    fn localized_catalogs_are_sorted_and_fall_back_per_key() {
        let mut files = data_mod(Some("fr-FR"));
        for (file, data) in [
            ("fr-FR", r#"{"z":"Z","foo_2":"B","abc":"A"}"#),
            ("zh-CN", r#"{"abc":"甲"}"#),
            ("zh", r#"{"abc":"一","foo_2":"乙"}"#),
            ("en", r#"{"z":"Zed","foo_2":"Bee"}"#),
            ("en-US", r#"{"z":"Zee"}"#),
            ("zh-Hant-TW", r#"{"z":"喔"}"#),
        ] {
            files.insert(format!("localization/{file}.json"), data.into());
        }
        normalize(&mut files).unwrap();
        assert_eq!(
            files["localization/zh-CN.json"],
            r#"{"abc":"甲","foo_2":"乙","z":"Z"}"#
        );
        assert_eq!(
            files["localization/en-US.json"],
            r#"{"abc":"A","foo_2":"Bee","z":"Zee"}"#
        );
        assert_eq!(files.len(), 4);

        let mut plain = data_mod(None);
        let untouched = r#"{ "z": "Z", "a": "A" }"#;
        plain.insert("localization/en-US.json".into(), untouched.into());
        normalize(&mut plain).unwrap();
        assert_eq!(plain["localization/en-US.json"], untouched);
        assert!(!plain.contains_key("localization/zh-CN.json"));
        let mut empty = data_mod(Some("fr"));
        normalize(&mut empty).unwrap();
        assert_eq!(empty.len(), 2);
    }

    #[test]
    fn the_entire_catalog_must_validate_including_unselected_languages() {
        let mut files = data_mod(Some("zh"));
        files.insert("localization/en.json".into(), r#"{"a":"A"}"#.into());
        assert!(normalize(&mut files.clone()).is_err());
        files.insert("localization/zh.json".into(), r#"{"a":"甲"}"#.into());
        for bad in [
            "localization/de_de.json",
            "localization/en/.json",
            "localization/de-DE.JSon",
            "localization/sub/de.json",
            "localization/de-de.json",
        ] {
            let mut sample = files.clone();
            sample.insert(bad.into(), "{}".into());
            assert!(normalize(&mut sample).is_err());
        }
        for bad in [
            r#"{"a":"A","\u0061":"B"}"#,
            r#"{"extra":"B"}"#,
            r#"{"a":null}"#,
            r#"{"a":" "}"#,
            r#"{"a":"\uFEFF"}"#,
            r#"{"a":3}"#,
            r#"{"a":{"x":"Y"}}"#,
            "[]",
            "null",
        ] {
            let mut sample = files.clone();
            sample.insert("localization/de.json".into(), bad.into());
            assert!(normalize(&mut sample).is_err(), "{bad}");
        }
        for key in ["0", "A", "a-bit", "_a", "é", &"a".repeat(49)] {
            let mut sample = files.clone();
            sample.insert(
                "localization/zh.json".into(),
                json!({"a":"A",(key):"B"}).to_string(),
            );
            assert!(normalize(&mut sample).is_err(), "{key}");
        }
    }

    #[test]
    fn catalog_limits_count_utf16_units_and_entries() {
        let mut files = data_mod(Some("en"));
        let mut table: BTreeMap<_, _> = (0..2047)
            .map(|i| (format!("label_{i}"), "x".to_owned()))
            .collect();
        let key = "x".repeat(48);
        table.insert(key.clone(), "🌍".repeat(128));
        let path = "localization/en.json".to_owned();
        files.insert(path.clone(), serde_json::to_string(&table).unwrap());
        assert!(normalize(&mut files.clone()).is_ok());
        table.insert("extra".into(), "x".into());
        files.insert(path.clone(), serde_json::to_string(&table).unwrap());
        assert!(normalize(&mut files.clone()).is_err());
        table.remove("extra");
        table.get_mut(&key).unwrap().push('x');
        files.insert(path, serde_json::to_string(&table).unwrap());
        assert!(normalize(&mut files).is_err());
    }

    #[test]
    fn localized_details_do_not_change_the_default_network_name() {
        let mut base = source(json!({}));
        let details = normalize(&mut base).unwrap().details;
        assert_eq!(details["name"], "coast");
        assert_eq!(details["default_locale"], "zh-CN");
        assert_eq!(details["short_desc"], "A light");
        let mut plain = source(json!({"name":"燈塔","long_desc":"readme.md"}));
        plain.insert("readme.md".into(), "# 一盏灯".into());
        assert_eq!(
            normalize(&mut plain).unwrap().details["description"],
            "# 一盏灯"
        );

        let metadata = json!({
            "default_locale":"zh-Hant-TW",
            "name":{"en":"Light","zh-Hant-TW":"燈塔"},
            "short_desc":{"en":"A light","zh-Hant-TW":"營火"},
            "long_desc":{"en":"doc/en.md","en-US":"doc/en.md","zh-Hant-TW":"doc/zh.TW.md"}
        });
        let mut files = source(metadata.clone());
        files.insert("doc/en.md".into(), "# English".into());
        files.insert("doc/zh.TW.md".into(), "# 說明".into());
        let details = normalize(&mut files).unwrap().details;
        for key in ["name", "short_desc", "default_locale"] {
            assert_eq!(details[key], metadata[key]);
        }
        assert_eq!(
            details["description"],
            json!({"en":"# English","en-US":"# English","zh-Hant-TW":"# 說明"})
        );
        assert_eq!(files, plain);
    }

    #[test]
    fn all_dictionary_entries_require_exact_tags_and_valid_content() {
        for tag in [
            "en",
            "zh-CN",
            "yue-Hant",
            "sr-Latn-BA",
            "es-419",
            "zh-Hant-001",
        ] {
            assert!(locale(tag));
        }
        for bad in [
            "",
            "x",
            "FRA",
            "zh-cn",
            "En-US",
            "eng_US",
            "zh-haNT",
            "en-Us",
            "en-Hant-CN-a",
            "zh-CHN",
            "de-42",
            "zh-中",
            "en-",
        ] {
            assert!(!locale(bad));
            assert!(normalize(&mut source(json!({"default_locale":bad}))).is_err());
        }
        for metadata in [
            json!({"name":{"zh-CN":"灯"}}),
            json!({"short_desc":{"zh-CN":"灯"}}),
            json!({"default_locale":"en","name":{}}),
            json!({"default_locale":"en","name":{"en-US":"Light"}}),
            json!({"default_locale":"en","name":{"en":"Light","de":"  "}}),
            json!({"default_locale":"en","name":{"en":"Light","de":"x".repeat(97)}}),
            json!({"default_locale":"en","name":{"en":"Light","fr":null}}),
            json!({"default_locale":"en","short_desc":{"en":"yes","FR":"non"}}),
            json!({"default_locale":"en","short_desc":{"en":"yes","fr":"x".repeat(161)}}),
            json!({"default_locale":"en","short_desc":{"en":"yes","fr":"a\nb"}}),
            json!({"default_locale":null}),
            json!({"default_locale":"en","name":false}),
            json!({"default_locale":"en","name":[]}),
        ] {
            assert!(
                normalize(&mut source(metadata.clone())).is_err(),
                "{metadata}"
            );
        }
        let mut duplicate = source(json!({"default_locale":"en","name":{"en":"Light"}}));
        let raw = duplicate.get_mut("manifest.cv.json").unwrap();
        *raw = raw.replace(r#""en":"Light""#, r#""en":"Light","\u0065n":"Other""#);
        assert!(normalize(&mut duplicate).is_err());
    }

    #[test]
    fn markdown_checks_each_path_and_charges_each_translation() {
        for bad in [
            "",
            "/readme.md",
            "../readme.md",
            "doc/./readme.md",
            "doc.v1/readme.md",
            "doc/.md",
            "doc/intro..en.md",
            "doc//readme.md",
            "doc/readme.MD",
            "missing.md",
            "file.txt",
            "empty.md",
        ] {
            let mut files =
                source(json!({"default_locale":"en","long_desc":{"en":"readme.md","zh":bad}}));
            files.insert("readme.md".into(), "# light".into());
            if bad != "missing.md" {
                files.insert(
                    bad.into(),
                    if bad == "empty.md" { "  " } else { "content" }.into(),
                );
            }
            assert!(normalize(&mut files).is_err(), "{bad:?}");
        }
        let mut files = source(json!({"long_desc":{"zh-CN":"readme.md"}}));
        files.insert("readme.md".into(), "# Light".into());
        assert!(normalize(&mut files).is_err());
        let mut many = json!({"default_locale":"en","long_desc":{
            "en":"readme.md","es":"readme.md","fr":"readme.md","zh":"readme.md"
        }});
        let exact = "灯".repeat(43690) + "ab";
        assert_eq!(exact.len(), 128 * 1024);
        let mut files = source(many.clone());
        files.insert("readme.md".into(), exact.clone());
        assert!(normalize(&mut files).is_ok());
        many["long_desc"]["de"] = json!("readme.md");
        let mut files = source(many);
        files.insert("readme.md".into(), exact.clone());
        assert!(normalize(&mut files).is_err());
        let mut files = source(json!({"long_desc":"readme.md"}));
        files.insert("readme.md".into(), exact + "x");
        assert!(normalize(&mut files).is_err());
    }
}
