use super::{Result, write};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn random() -> String {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    BASE64.encode(bytes)
}
fn hash(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|h| h.to_string())
        .map_err(|_| "failed")
}
fn valid(input: &str) -> bool {
    (12..=128).contains(&input.chars().count())
        && !input.trim().is_empty()
        && !input.chars().any(char::is_control)
}
#[derive(Serialize, Deserialize)]
struct Credentials {
    password: String,
    token: Option<[u8; 32]>,
}
pub struct Auth {
    path: PathBuf,
    record: Credentials,
    temporary: bool,
    sessions: HashMap<String, Instant>,
    failures: Vec<Instant>,
}
impl Auth {
    pub fn open(root: &Path) -> Option<(Self, Option<String>)> {
        let path = root.join("auth.json");
        let mut initial = None;
        let record = if path.try_exists().ok()? {
            let record: Credentials = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
            PasswordHash::new(&record.password).ok()?;
            record
        } else {
            if root.join("audit.json").try_exists().ok()? {
                return None;
            }
            // Bootstrap secrets live for one server process only, never in a world or config.
            let secret = random();
            let password = hash(&secret).ok()?;
            initial = Some(secret);
            Credentials {
                password,
                token: None,
            }
        };
        Some((
            Self {
                path,
                record,
                temporary: initial.is_some(),
                sessions: HashMap::new(),
                failures: vec![],
            },
            initial,
        ))
    }
    pub fn token_enabled(&self) -> bool {
        self.record.token.is_some()
    }
    pub fn agent(&self, value: &str) -> bool {
        !self.temporary && self.record.token == Some(Sha256::digest(value.as_bytes()).into())
    }
    pub fn state(&self, key: &str) -> &'static str {
        if !self
            .sessions
            .get(key)
            .is_some_and(|until| *until > Instant::now())
        {
            "guest"
        } else if self.temporary {
            "change"
        } else {
            "ready"
        }
    }
    fn verify(&mut self, password: &str) -> Result<()> {
        self.failures
            .retain(|at| at.elapsed() < Duration::from_secs(60));
        if self.failures.len() >= 6 {
            return Err("limited");
        }
        let stored = PasswordHash::new(&self.record.password).map_err(|_| "failed")?;
        if !valid(password)
            || Argon2::default()
                .verify_password(password.as_bytes(), &stored)
                .is_err()
        {
            self.failures.push(Instant::now());
            return Err("auth");
        }
        self.failures.clear();
        Ok(())
    }
    pub fn login(&mut self, password: &str) -> Result<String> {
        self.verify(password)?;
        self.sessions.retain(|_, until| *until > Instant::now());
        if self.sessions.len() >= 16 {
            return Err("limited");
        }
        Ok(self.issue())
    }
    fn issue(&mut self) -> String {
        let key = random();
        self.sessions.insert(
            key.clone(),
            Instant::now() + Duration::from_secs(if self.temporary { 900 } else { 28800 }),
        );
        key
    }
    pub fn logout(&mut self, key: &str) {
        self.sessions.remove(key);
    }
    fn persist(&mut self, next: Credentials) -> Result<()> {
        write(
            &self.path,
            &serde_json::to_vec(&next).map_err(|_| "failed")?,
        )
        .map_err(|_| "failed")?;
        self.record = next;
        Ok(())
    }
    pub fn change(&mut self, key: &str, current: &str, password: &str) -> Result<String> {
        match self.state(key) {
            "ready" => self.verify(current)?,
            "change" => (),
            _ => return Err("auth"),
        }
        if !valid(password)
            || Argon2::default()
                .verify_password(
                    password.as_bytes(),
                    &PasswordHash::new(&self.record.password).map_err(|_| "failed")?,
                )
                .is_ok()
        {
            return Err("weak");
        }
        self.persist(Credentials {
            password: hash(password)?,
            token: None,
        })?;
        self.sessions.clear();
        self.temporary = false;
        Ok(self.issue())
    }
    pub fn token(&mut self, enabled: bool) -> Result<Option<String>> {
        let token = enabled.then(random);
        self.persist(Credentials {
            password: self.record.password.clone(),
            token: token.as_ref().map(|t| Sha256::digest(t.as_bytes()).into()),
        })?;
        Ok(token)
    }
}
