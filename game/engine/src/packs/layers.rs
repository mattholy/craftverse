use super::{Kind, LoadError, resolve::Candidate, validate_effect};
use crate::{
    registry::StableId,
    texture::{Texture, TextureIndex},
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Local preferences never grant capabilities or change dependency resolution.
#[derive(Default)]
pub struct Profile {
    /// Low to high. Unlisted overlays retain lock order below listed ones.
    pub priority: Vec<String>,
    pub settings: BTreeMap<StableId, Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Origin {
    Pack(String),
    User,
}

#[derive(Default)]
pub struct Layers {
    textures: TextureIndex,
    sources: BTreeMap<StableId, Vec<String>>,
    settings: BTreeMap<StableId, (Value, Origin)>,
    shader: Option<(String, String)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tile {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Layers {
    pub fn textures(&self) -> &TextureIndex {
        &self.textures
    }
    /// Default first, winning provider last.
    pub fn providers(&self, id: &str) -> &[String] {
        self.sources.get(id).map_or(&[], Vec::as_slice)
    }
    pub fn setting(&self, key: &str) -> Option<&(Value, Origin)> {
        self.settings.get(key)
    }
    pub fn shader(&self) -> Option<(&str, &str)> {
        self.shader
            .as_ref()
            .map(|(id, json)| (id.as_str(), json.as_str()))
    }

    pub(super) fn build(plan: &[Candidate<'_>], profile: &Profile) -> Result<Self, LoadError> {
        let mut layers = Self::default();
        if profile.priority.iter().collect::<BTreeSet<_>>().len() != profile.priority.len() {
            return Err(LoadError::Profile);
        }
        let mut ordered = plan.iter().collect::<Vec<_>>();
        // Keep default texture slots independent of the overlay order.
        ordered.sort_by_key(|p| match p.manifest.kind {
            Kind::Mod { .. } => (false, None, Some(p.manifest.id.as_str())),
            _ => (
                true,
                profile.priority.iter().position(|id| id == &p.manifest.id),
                None,
            ),
        });
        for item in ordered {
            let pack = &item.manifest;
            let base = matches!(pack.kind, Kind::Mod { .. });
            let invalid = |path: &str| LoadError::InvalidFile {
                pack: pack.id.clone(),
                path: path.into(),
            };
            for file in item.record.files {
                let error = || invalid(file.path);
                match file.path {
                    "assets/textures.json" => {
                        let tiles: BTreeMap<StableId, Tile> = file.parse().map_err(|_| error())?;
                        for (id, tile) in tiles {
                            if tile.width.max(tile.height) > 4096 {
                                return Err(error());
                            }
                            let texture = Texture::new(tile.width, tile.height, tile.rgba)
                                .map_err(|_| error())?;
                            if base {
                                if !owns(&pack.id, &id) {
                                    return Err(error());
                                }
                                layers
                                    .textures
                                    .insert(id.clone(), texture)
                                    .map_err(|_| error())?;
                            } else {
                                layers
                                    .textures
                                    .replace(id.as_str(), texture)
                                    .map_err(|_| error())?;
                            }
                            layers.sources.entry(id).or_default().push(pack.id.clone());
                        }
                    }
                    "config.json" => {
                        let settings: BTreeMap<StableId, Value> =
                            file.parse().map_err(|_| error())?;
                        for (id, value) in settings {
                            if base && !owns(&pack.id, &id) {
                                return Err(error());
                            }
                            if !layers.set(id, value, Origin::Pack(pack.id.clone()), base) {
                                return Err(error());
                            }
                        }
                    }
                    "effects.json" => {
                        if layers.shader.is_some() || validate_effect(file.json).is_err() {
                            return Err(error());
                        }
                        layers.shader = Some((pack.id.clone(), file.json.into()));
                    }
                    _ => {}
                }
            }
            if matches!(pack.kind, Kind::Shader { .. }) && item.record.files.is_empty() {
                return Err(invalid("effects.json"));
            }
        }
        for (id, value) in &profile.settings {
            if !layers.set(id.clone(), value.clone(), Origin::User, false) {
                return Err(LoadError::Profile);
            }
        }
        Ok(layers)
    }

    fn set(&mut self, id: StableId, value: Value, origin: Origin, base: bool) -> bool {
        if !matches!(value, Value::Bool(_) | Value::String(_) | Value::Number(_)) {
            return false;
        }
        if !base
            && !self.settings.get(&id).is_some_and(|(old, _)| {
                std::mem::discriminant(old) == std::mem::discriminant(&value)
            })
        {
            return false;
        }
        self.settings.insert(id, (value, origin));
        true
    }
}

fn owns(pack: &str, id: &StableId) -> bool {
    id.as_str()
        .split_once(':')
        .is_some_and(|(ns, _)| ns == pack)
}
