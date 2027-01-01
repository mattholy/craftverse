//! The service principal never joins a world. Only its audit signatures leave memory.
use super::{Result, write};
use pgp::{
    composed::{
        Deserializable, DetachedSignature, KeyType, SecretKeyParamsBuilder, SignedSecretKey,
    },
    crypto::hash::HashAlgorithm,
    types::Password,
};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, time::SystemTime};

pub struct Administrator {
    key: SignedSecretKey,
    pub events: Vec<Event>,
}
#[derive(Deserialize, Serialize)]
pub struct Event {
    at: u64,
    source: String,
    action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Journal {
    events: Vec<Event>,
    signature: String,
}
impl Administrator {
    pub fn open(root: &Path) -> Option<Self> {
        let path = root.join("admin.asc");
        let key = if path.try_exists().ok()? {
            SignedSecretKey::from_armor_single(fs::read(&path).ok()?.as_slice())
                .ok()?
                .0
        } else {
            if root.join("audit.json").try_exists().ok()?
                || root.join("auth.json").try_exists().ok()?
            {
                return None;
            }
            let params = SecretKeyParamsBuilder::default()
                .key_type(KeyType::Ed25519Legacy)
                .can_certify(true)
                .can_sign(true)
                .primary_user_id("Craftverse Server <admin@localhost>".into())
                .build()
                .ok()?;
            let key = params
                .generate(OsRng)
                .ok()?
                .sign(OsRng, &Password::empty())
                .ok()?;
            write(&path, &key.to_armored_bytes(Default::default()).ok()?).ok()?;
            key
        };
        key.verify().ok()?;
        let public = key.signed_public_key();
        let file = root.join("admin.pub.asc");
        let certificate = public.to_armored_bytes(Default::default()).ok()?;
        if file.try_exists().ok()? {
            if fs::read(file).ok()? != certificate {
                return None;
            }
        } else {
            write(&file, &certificate).ok()?;
        }
        let mut events = Vec::new();
        let audit = root.join("audit.json");
        if audit.try_exists().ok()? {
            let data: Journal = serde_json::from_slice(&fs::read(audit).ok()?).ok()?;
            let sig = DetachedSignature::from_armor_single(data.signature.as_bytes())
                .ok()?
                .0;
            sig.verify(
                &public.primary_key,
                &serde_json::to_vec(&data.events).ok()?[..],
            )
            .ok()?;
            events = data.events;
        }
        Some(Self { key, events })
    }
    pub fn record(
        &mut self,
        root: &Path,
        source: &str,
        action: &str,
        target: Option<&str>,
    ) -> Result<()> {
        let at = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|_| "failed")?
            .as_millis() as u64;
        self.events.push(Event {
            at,
            source: source.into(),
            action: action.into(),
            target: target.map(str::to_owned),
        });
        if self.events.len() > 200 {
            self.events.remove(0);
        }
        let data = serde_json::to_vec(&self.events).map_err(|_| "failed")?;
        let signature = DetachedSignature::sign_binary_data(
            OsRng,
            &self.key.primary_key,
            &Password::empty(),
            HashAlgorithm::Sha256,
            data.as_slice(),
        )
        .and_then(|sig| sig.to_armored_string(Default::default()))
        .map_err(|_| "failed")?;
        let bytes =
            serde_json::to_vec(&serde_json::json!({"events":self.events,"signature":signature}))
                .map_err(|_| "failed")?;
        write(&root.join("audit.json"), &bytes).map_err(|_| "failed")
    }
}
