//! Native host messages. WASM reports stable codes to the browser instead.
use std::{collections::BTreeMap, env};

pub struct Messages(BTreeMap<String, String>);

impl Messages {
    /// Embedded catalogs keep standalone binaries independent of their working directory.
    pub fn from_env(section: &str, zh: &str, en: &str) -> Self {
        let locale = ["CV_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|key| env::var(key).ok())
            .find(|value| !value.trim().is_empty())
            .unwrap_or_default();
        Self::select(section, zh, en, &locale)
    }

    fn select(section: &str, zh: &str, en: &str, locale: &str) -> Self {
        let read = |json: &str| {
            let catalog: serde_json::Value =
                serde_json::from_str(json).expect("invalid embedded catalog");
            serde_json::from_value::<BTreeMap<String, String>>(catalog[section].clone())
                .expect("invalid message section")
        };
        let mut messages = read(zh);
        if locale
            .trim()
            .split(['-', '_', '.', '@'])
            .next()
            .is_some_and(|v| v.eq_ignore_ascii_case("en"))
        {
            messages.extend(read(en));
        }
        Self(messages)
    }

    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        self.0.get(key).map_or(key, String::as_str)
    }

    pub fn with_value(&self, key: &str, value: &str) -> String {
        self.text(key).replace("{value}", value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_language_and_falls_back_per_key() {
        let select = |tag| {
            Messages::select(
                "test",
                r#"{"test":{"a":"zh","b":"{value}"}}"#,
                r#"{"test":{"a":"en"}}"#,
                tag,
            )
        };
        for tag in ["en", "en-GB", "EN_US.UTF-8"] {
            assert_eq!(select(tag).text("a"), "en");
            assert_eq!(select(tag).with_value("b", "{value}!"), "{value}!");
        }
        for tag in ["", "C", "fr-FR", "zh_CN", "english"] {
            assert_eq!(select(tag).text("a"), "zh");
        }
    }
}
