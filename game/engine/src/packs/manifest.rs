use crate::registry::{RegistrationError, Source, valid_name, valid_package_id};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub entry: String,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Kind {
    Mod {
        #[serde(default, deserialize_with = "present")]
        script: Option<Script>,
    },
    Resource {},
    Shader {
        graph: String,
    },
    Modpack {},
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "any")]
    pub engine: String,
    #[serde(default, deserialize_with = "present")]
    pub license: Option<String>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
    #[serde(default)]
    pub conflicts: BTreeMap<String, String>,
    /// Local permission names only. The host owns all player grants.
    #[serde(default, deserialize_with = "present")]
    pub permission: Option<Vec<String>>,
    #[serde(flatten)]
    pub kind: Kind,
}

fn any() -> String {
    "*".into()
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn version(s: &str) -> bool {
    semver::Version::parse(s).is_ok_and(|v| {
        v.pre.is_empty() && v.build.is_empty() && v.major.max(v.minor).max(v.patch) < 1_000_000_000
    })
}

pub(super) fn requirement(s: &str) -> bool {
    s == "*" || version(s.strip_prefix(['^', '~', '=']).unwrap_or(s))
}

impl Manifest {
    pub fn parse(source: Source<'_>) -> Result<Self, RegistrationError> {
        let pack: Self = source.parse()?;
        let valid_kind = match &pack.kind {
            Kind::Mod { script: Some(s) } => {
                s.entry == "scripts/main.wasm"
                    && s.capabilities.iter().all(|key| valid_name(key))
                    && s.capabilities.iter().collect::<BTreeSet<_>>().len() == s.capabilities.len()
            }
            Kind::Mod { script: None } | Kind::Resource {} => true,
            Kind::Shader { graph } => graph == "effects.json",
            Kind::Modpack {} => !pack.dependencies.is_empty(),
        };
        if pack.format != 1
            || !valid_package_id(&pack.id)
            || pack.permission.as_ref().is_some_and(|names| {
                !matches!(pack.kind, Kind::Mod { .. })
                    || !names.iter().all(|name| valid_package_id(name))
                    || names.iter().collect::<BTreeSet<_>>().len() != names.len()
            })
            || pack.name.is_empty()
            || !version(&pack.version)
            || !requirement(&pack.engine)
            || pack.license.as_ref().is_some_and(String::is_empty)
            || !pack
                .dependencies
                .iter()
                .chain(&pack.conflicts)
                .all(|(id, req)| valid_package_id(id) && requirement(req))
            || !valid_kind
        {
            return Err(RegistrationError::new(source.path, "invalid pack manifest"));
        }
        Ok(pack)
    }
}
