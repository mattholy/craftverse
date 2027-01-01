//! Only structured operational events are logged. Never copy stderr, request
//! bodies, bootstrap passwords, signatures or token responses into the panel.
use super::write;
use craftverse_engine::localization::Messages;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};
use tokio::sync::watch;

pub(crate) struct Console {
    file: PathBuf,
    lines: Mutex<VecDeque<Value>>,
    messages: Messages,
    errors: Messages,
    pub changes: watch::Sender<()>,
}
impl Console {
    pub fn open(root: &Path) -> Option<Arc<Self>> {
        let file = root.join("console.json");
        let lines: VecDeque<Value> = if file.try_exists().ok()? {
            serde_json::from_slice(&fs::read(&file).ok()?).ok()?
        } else {
            VecDeque::new()
        };
        if lines.len() > 300 {
            return None;
        }
        let messages = |section| {
            Messages::from_env(
                section,
                include_str!("../localization/zh-CN.json"),
                include_str!("../localization/en-US.json"),
            )
        };
        Some(Arc::new(Self {
            file,
            lines: Mutex::new(lines),
            messages: messages("console"),
            errors: messages("errors"),
            changes: watch::channel(()).0,
        }))
    }

    pub fn record(&self, code: &str, name: &str) {
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() >= 300 {
            lines.pop_front();
        }
        let at = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        lines.push_back(json!({"at":at,"code":code,"args":{"name":name}}));
        let name = if code == "failed" {
            self.errors.text(name)
        } else {
            name
        };
        eprintln!("{}", self.messages.text(code).replace("{name}", name));
        if write(&self.file, &serde_json::to_vec(&*lines).unwrap()).is_err() {
            eprintln!("{}", self.messages.text("saveFailed"));
        }
        self.changes.send_replace(());
    }
    pub fn lines(&self) -> Value {
        json!(*self.lines.lock().unwrap_or_else(|e| e.into_inner()))
    }
}
