//! Import both share and migration archives as independent public copies.
//! No identity, grant or personal inventory is inherited by the new server.
use super::*;
use std::collections::BTreeMap;

pub struct Archive {
    pub seed: String,
    pub mode: String,
    head: Manifest,
    envelope: Envelope,
    frames: Vec<u8>,
}

fn next<'a>(bytes: &mut &'a [u8]) -> Option<&'a str> {
    let (size, rest) = bytes.split_at_checked(4)?;
    let size = u32::from_be_bytes(size.try_into().ok()?) as usize;
    if !(1..=MAX_FRAME).contains(&size) {
        return None;
    }
    let (text, tail) = rest.split_at_checked(size)?;
    *bytes = tail;
    std::str::from_utf8(text).ok()
}

impl Archive {
    pub fn read(base64: &str) -> Option<Self> {
        let mut frames = STANDARD.decode(base64).ok()?;
        if frames.len() > 64 * 1024 * 1024 {
            return None;
        }
        let mut input = frames.as_slice();
        let raw = next(&mut input)?;
        let mut envelope: Envelope = serde_json::from_str(raw).ok()?;
        let checksum = envelope.checksum.take()?;
        if envelope.format != "CVWORLD/1"
            || !matches!(envelope.mode.as_str(), "share" | "migration")
            || digest(&envelope)? != checksum
        {
            return None;
        }
        let head: Manifest = serde_json::from_str(&envelope.head).ok()?;
        let preview = &envelope.preview;
        let keys = &head.save.records;
        if head.version != 2
            || head.save.revision == 0
            || head.name != preview.name
            || head.seed != preview.seed
            || !crate::members::valid_text(&head.name, 48)
            || head.id.len() != 36
            || !head.id.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
            || preview.regions != keys.keys().filter(|k| k.starts_with("surface/")).count()
            || preview.players != keys.keys().filter(|k| k.starts_with("player/")).count()
            || (envelope.mode == "share" && preview.players != 0)
        {
            return None;
        }
        let offset = frames.len() - input.len();
        frames.drain(..offset);
        Some(Self {
            seed: head.seed.clone(),
            mode: head.mode.clone(),
            head,
            envelope,
            frames,
        })
    }

    pub fn validate(self, play: &mut Play) -> Option<BTreeMap<String, String>> {
        let head = self.head;
        if head.save.lock != play.package_lock() || head.save.recipe != play.recipe() {
            return None;
        }
        let lock: Lock = serde_json::from_str(&head.save.lock).ok()?;
        if self.envelope.packages.len() != lock.packages.len()
            || !self
                .envelope
                .packages
                .iter()
                .zip(&lock.packages)
                .all(|(pin, p)| {
                    pin.namespace == p.id
                        && pin.version == p.version
                        && pin.digest == p.digest
                        && pin.source == p.source
                })
        {
            return None;
        }
        let mut input = self.frames.as_slice();
        let mut records = BTreeMap::new();
        for (key, hash) in head.save.records {
            let data = next(&mut input)?;
            if digest([head.id.as_str(), &key, data])? != hash {
                return None;
            }
            let text = match key.as_str() {
                "simulation" => play.shared_simulation(data)?,
                "realm" => {
                    if !play.check_realm(&head.id, &head.save.lock, &STANDARD.decode(data).ok()?) {
                        return None;
                    }
                    records.insert("source".into(), head.id.clone());
                    data.into()
                }
                k if k.starts_with("surface/") && play.inspect_region(k, data) => data.into(),
                k if k.starts_with("player/") && self.envelope.mode == "migration" => {
                    if base64::engine::general_purpose::URL_SAFE_NO_PAD
                        .decode(&k[7..])
                        .ok()?
                        .len()
                        != 32
                        || !serde_json::from_str::<serde_json::Value>(data)
                            .ok()?
                            .is_object()
                    {
                        return None;
                    }
                    continue;
                }
                _ => return None,
            };
            records.insert(key, text);
        }
        input.is_empty().then_some(records)
    }
}
