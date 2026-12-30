use super::{
    Kind, Lock, Package, ResolveError,
    resolve::{Candidate, select},
};
use crate::registry::{RegistrationError, Registry, Source, valid_name};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    Resolve(ResolveError),
    LockMismatch,
    ScriptUnsupported(String),
    InvalidFile { pack: String, path: String },
    Register(RegistrationError),
}

/// The old selection stays live until a complete replacement has succeeded.
pub struct Active {
    lock: Lock,
    registry: Registry,
}

impl Default for Active {
    fn default() -> Self {
        Self {
            lock: Lock {
                format: 1,
                engine: crate::VERSION.into(),
                packages: vec![],
            },
            registry: Registry::default(),
        }
    }
}

impl Active {
    pub fn lock(&self) -> &Lock {
        &self.lock
    }
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn activate(
        &mut self,
        packages: &[Package<'_>],
        roots: &BTreeMap<String, String>,
    ) -> Result<(), LoadError> {
        self.replace(packages, roots, None)
    }

    /// Reopen an exact selection even if more recent versions are available.
    pub fn restore(&mut self, packages: &[Package<'_>], lock: &Lock) -> Result<(), LoadError> {
        let roots = lock
            .packages
            .iter()
            .map(|p| (p.id.clone(), p.version.clone()))
            .collect();
        self.replace(packages, &roots, Some(lock))
    }

    fn replace(
        &mut self,
        packages: &[Package<'_>],
        roots: &BTreeMap<String, String>,
        expected: Option<&Lock>,
    ) -> Result<(), LoadError> {
        let (lock, plan) = select(packages, roots).map_err(LoadError::Resolve)?;
        if expected.is_some_and(|old| *old != lock) {
            return Err(LoadError::LockMismatch);
        }
        let checked = plan
            .into_iter()
            .map(validate)
            .collect::<Result<Vec<_>, _>>()?;
        let mut registry = Registry::default();
        for (item, blocks) in checked {
            if matches!(item.manifest.kind, Kind::Mod { .. }) {
                registry
                    .register_mod(item.manifest, item.record.source, &blocks)
                    .map_err(LoadError::Register)?;
            }
        }
        *self = Self { lock, registry };
        Ok(())
    }
}

fn validate(item: Candidate<'_>) -> Result<(Candidate<'_>, Vec<Source<'_>>), LoadError> {
    let pack = &item.manifest;
    if matches!(pack.kind, Kind::Mod { script: Some(_) }) {
        return Err(LoadError::ScriptUnsupported(pack.id.clone()));
    }
    let mut paths = BTreeSet::new();
    let mut blocks = Vec::new();
    for &file in item.record.files {
        if !paths.insert(file.path)
            || !matches!(pack.kind, Kind::Mod { .. })
            || !file
                .path
                .strip_prefix("data/blocks/")
                .and_then(|s| s.strip_suffix(".json"))
                .is_some_and(valid_name)
        {
            return Err(LoadError::InvalidFile {
                pack: pack.id.clone(),
                path: file.path.into(),
            });
        }
        blocks.push(file);
    }
    Ok((item, blocks))
}
