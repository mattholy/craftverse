//! World-scoped grants are keyed by verified public keys. They never enter world exports.
use craftverse_engine::registry::StableId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const BUILD: &str = "server:permission:build";
pub const CHAT: &str = "server:permission:chat";

pub(crate) fn valid_text(text: &str, limit: usize) -> bool {
    !text.trim().is_empty()
        && text.encode_utf16().count() <= limit
        && !text.chars().any(char::is_control)
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Profile {
    pub name: String,
    pub banned: bool,
    pub permissions: Vec<StableId>,
}

impl Profile {
    pub fn has(&self, permission: &str) -> bool {
        self.permissions.iter().any(|id| id.as_str() == permission)
    }
    fn valid(&self) -> bool {
        valid_text(&self.name, 32)
            && self.permissions.len() == usize::from(self.has(BUILD)) + usize::from(self.has(CHAT))
    }
}

#[derive(Default)]
pub(crate) struct History(VecDeque<Value>, PathBuf);

impl History {
    pub fn open(dir: &Path) -> Option<Self> {
        let file = dir.join("chat.json");
        let lines: VecDeque<Value> = if file.try_exists().ok()? {
            serde_json::from_slice(&fs::read(&file).ok()?).ok()?
        } else {
            VecDeque::new()
        };
        (lines.len() <= 100).then_some(Self(lines, file))
    }
    pub fn persist(&self) -> bool {
        crate::panel::write(&self.1, &serde_json::to_vec(&self.0).unwrap()).is_ok()
    }

    pub fn append(&mut self, sender: Option<(&str, u64)>, text: &str) -> String {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let (name, id) = sender
            .map(|(name, id)| (name, id.to_string()))
            .unwrap_or_default();
        let line = json!({"at":at,"system":sender.is_none(),"name":name,"id":id,"text":text});
        if self.0.len() == 100 {
            self.0.pop_front();
        }
        self.0.push_back(line.clone());
        json!({"chat":line}).to_string()
    }

    pub fn lines(&self) -> &VecDeque<Value> {
        &self.0
    }
}

pub(crate) struct Directory {
    path: PathBuf,
    pub known: BTreeMap<String, Profile>,
    default_build: bool,
}

impl Directory {
    pub fn open(dir: &Path, default_build: bool) -> Option<Self> {
        let path = dir.join("members.json");
        let known: BTreeMap<String, Profile> = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).ok()?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(_) => return None,
        };
        if !known.iter().all(|(id, p)| {
            id.strip_prefix("player/").is_some_and(|key| {
                key.len() == 64 && key.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f'))
            }) && p.valid()
        }) {
            return None;
        }
        Some(Self {
            path,
            known,
            default_build,
        })
    }

    /// Register only after successful proof. Renaming preserves all previous grants.
    pub fn register(&mut self, id: &str, name: &str) -> Result<bool, &'static str> {
        if let Some(profile) = self.known.get(id) {
            if profile.banned {
                return Err("member");
            }
            if profile.name == name {
                return Ok(profile.has(BUILD));
            }
        }
        let profile = if let Some(existing) = self.known.get(id) {
            Profile {
                name: name.to_owned(),
                ..existing.clone()
            }
        } else {
            let mut permissions = vec![StableId::try_from(CHAT.to_owned()).map_err(|_| "invalid")?];
            if self.default_build {
                permissions.push(StableId::try_from(BUILD.to_owned()).map_err(|_| "invalid")?);
            }
            Profile {
                name: name.to_owned(),
                banned: false,
                permissions,
            }
        };
        let build = profile.has(BUILD);
        self.replace(id, profile)?;
        Ok(build)
    }

    pub fn change(
        &mut self,
        id: &str,
        action: &str,
        permissions: &[String],
    ) -> Result<(), &'static str> {
        let mut profile = self.known.get(id).ok_or("member")?.clone();
        match action {
            "ban" | "unban" if permissions.is_empty() => profile.banned = action == "ban",
            "permissions" if permissions.len() <= 2 => {
                profile.permissions = permissions
                    .iter()
                    .map(|s| StableId::try_from(s.clone()).map_err(|_| "invalid"))
                    .collect::<Result<_, _>>()?;
            }
            _ => return Err("invalid"),
        }
        self.replace(id, profile)
    }

    fn replace(&mut self, id: &str, profile: Profile) -> Result<(), &'static str> {
        if !profile.valid() {
            return Err("invalid");
        }
        let mut next = self.known.clone();
        next.insert(id.to_owned(), profile);
        let data = serde_json::to_vec(&next).map_err(|_| "storage")?;
        crate::panel::write(&self.path, &data).map_err(|_| "storage")?;
        self.known = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_and_bans_follow_only_the_complete_key() {
        let root = std::env::temp_dir().join(format!("cv-members-{}", getrandom::u64().unwrap()));
        fs::create_dir(&root).unwrap();
        let a = format!("player/{}a", "1".repeat(63));
        let b = format!("player/{}b", "1".repeat(63));
        let mut dir = Directory::open(&root, false).unwrap();
        assert!(!dir.register(&a, "River").unwrap());
        assert!(!dir.register(&b, "River").unwrap());
        assert!(dir.known[&a].has(CHAT));
        assert_eq!(dir.change(&a[..20], "ban", &[]), Err("member"));
        for bad in [
            vec!["server:build".into()],
            vec!["server:item:build".into()],
            vec!["coast:permission:build".into()],
            vec![BUILD.into(), BUILD.into()],
            vec!["server:permission:admin".into()],
        ] {
            assert_eq!(dir.change(&a, "permissions", &bad), Err("invalid"));
        }
        assert!(!dir.known[&a].has(BUILD));
        dir.change(&a, "permissions", &[BUILD.into()]).unwrap();
        dir.change(&b, "ban", &[]).unwrap();
        let mut reopened = Directory::open(&root, true).unwrap();
        assert!(reopened.register(&a, "Hill").unwrap());
        assert!(!reopened.known[&a].has(CHAT));
        assert!(reopened.register(&b, "Hill").is_err());
        reopened.change(&b, "unban", &[]).unwrap();
        assert!(!reopened.register(&b, "Hill").unwrap());
        assert!(reopened.known[&b].has(CHAT));
        fs::write(&reopened.path, b"broken").unwrap();
        assert!(Directory::open(&root, false).is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn owner_notice_has_no_player_identifier_and_history_is_bounded() {
        let mut log = History::default();
        for i in 0..100 {
            log.append(Some(("River", i)), "hello");
        }
        let wire = log.append(None, "Maintenance soon");
        let packet: Value = serde_json::from_str(&wire).unwrap();
        assert_eq!(log.lines().len(), 100);
        assert_eq!(log.lines()[0]["id"], "1");
        assert_eq!(packet["chat"]["system"], true);
        assert_eq!(packet["chat"]["name"], "");
        assert_eq!(packet["chat"]["id"], "");
        assert_eq!(packet["chat"]["text"], "Maintenance soon");
        assert!(!valid_text("    ", 160));
        assert!(!valid_text("hi\n", 160));
        assert!(!valid_text(&"x".repeat(161), 160));
    }
}
