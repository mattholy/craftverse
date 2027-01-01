use super::{
    Kind, Layers, Lock, Package, Profile, ResolveError,
    permissions::Permissions,
    resolve::{Candidate, select},
};
use crate::registry::{RegistrationError, Registry, Source, valid_name};
use crate::terrain::dimensions::Catalog;
use crate::workshop::Workshop;
use crate::{
    mod_host::{Approval, Fault, PrivateState, Program, Signal},
    schedule::Sender,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    Resolve(ResolveError),
    LockMismatch,
    Profile,
    Script { pack: String, fault: Fault },
    InvalidFile { pack: String, path: String },
    Register(RegistrationError),
    World(String),
    Workshop { pack: String, reason: String },
}

/// The old selection stays live until a complete replacement has succeeded.
pub struct Active {
    lock: Lock,
    registry: Registry,
    layers: Layers,
    catalog: Catalog,
    workshop: Workshop,
    scripts: BTreeMap<String, Program>,
    pub(super) permissions: Permissions,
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
            layers: Layers::default(),
            catalog: Catalog::default(),
            workshop: Workshop::default(),
            scripts: BTreeMap::new(),
            permissions: Permissions::default(),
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

    pub fn workshop(&self) -> &Workshop {
        &self.workshop
    }
    pub fn into_parts(self) -> (Lock, Registry, Catalog, Workshop) {
        (self.lock, self.registry, self.catalog, self.workshop)
    }
    pub fn into_workshop(self) -> Workshop {
        self.workshop
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn layers(&self) -> &Layers {
        &self.layers
    }
    pub fn activate(
        &mut self,
        packages: &[Package<'_>],
        roots: &BTreeMap<String, String>,
    ) -> Result<(), LoadError> {
        self.activate_with(packages, roots, &Profile::default())
    }
    pub fn activate_with(
        &mut self,
        packages: &[Package<'_>],
        roots: &BTreeMap<String, String>,
        profile: &Profile,
    ) -> Result<(), LoadError> {
        self.activate_authorized(packages, roots, profile, &[])
    }

    pub fn activate_authorized(
        &mut self,
        packages: &[Package<'_>],
        roots: &BTreeMap<String, String>,
        profile: &Profile,
        approvals: &[Approval<'_>],
    ) -> Result<(), LoadError> {
        self.replace(packages, roots, None, profile, approvals)
    }

    /// Reopen an exact selection even if more recent versions are available.
    pub fn restore(&mut self, packages: &[Package<'_>], lock: &Lock) -> Result<(), LoadError> {
        self.restore_with(packages, lock, &Profile::default())
    }

    pub fn restore_with(
        &mut self,
        packages: &[Package<'_>],
        lock: &Lock,
        profile: &Profile,
    ) -> Result<(), LoadError> {
        self.restore_authorized(packages, lock, profile, &[])
    }

    pub fn restore_authorized(
        &mut self,
        packages: &[Package<'_>],
        lock: &Lock,
        profile: &Profile,
        approvals: &[Approval<'_>],
    ) -> Result<(), LoadError> {
        let roots = lock
            .packages
            .iter()
            .map(|p| (p.id.clone(), p.version.clone()))
            .collect();
        self.replace(packages, &roots, Some(lock), profile, approvals)
    }

    /// Deliver only to the original locked recipient, even after a pack switch.
    pub fn dispatch(
        &self,
        signal: &Signal,
        sender: &mut Sender<'_, Signal>,
        private: &mut PrivateState,
    ) -> Result<(), Fault> {
        if !self.lock.packages.contains(&signal.target) {
            return Err(Fault::Inactive);
        }
        let program = self.scripts.get(&signal.target.id).ok_or(Fault::Inactive)?;
        program.dispatch(signal, sender, private)
    }

    fn replace(
        &mut self,
        packages: &[Package<'_>],
        roots: &BTreeMap<String, String>,
        expected: Option<&Lock>,
        profile: &Profile,
        approvals: &[Approval<'_>],
    ) -> Result<(), LoadError> {
        let (lock, plan) = select(packages, roots).map_err(LoadError::Resolve)?;
        if expected.is_some_and(|old| *old != lock) {
            return Err(LoadError::LockMismatch);
        }
        let files = plan.iter().map(validate).collect::<Result<Vec<_>, _>>()?;
        let mut scripts = BTreeMap::new();
        for (package, item) in lock.packages.iter().zip(&plan) {
            if let Kind::Mod {
                script: Some(script),
            } = &item.manifest.kind
            {
                let program = Program::authorize(package, script, approvals).map_err(|fault| {
                    LoadError::Script {
                        pack: package.id.clone(),
                        fault,
                    }
                })?;
                scripts.insert(package.id.clone(), program);
            }
        }
        let layers = Layers::build(&plan, profile)?;
        let catalog = Catalog::freeze_packs(plan.iter().filter_map(|item| {
            let file = item
                .record
                .files
                .iter()
                .find(|file| file.path == "data/worldgen.json")?;
            Some((&item.manifest, file.json))
        }))
        .map_err(LoadError::World)?;
        let mut registry = Registry::default();
        let mut workshop = Workshop::default();
        for (item, blocks) in plan.into_iter().zip(files) {
            if matches!(item.manifest.kind, Kind::Mod { .. }) {
                let id = item.manifest.id.clone();
                registry
                    .register_mod(item.manifest, item.record.source, &blocks)
                    .map_err(LoadError::Register)?;
                if let Some(file) = item
                    .record
                    .files
                    .iter()
                    .find(|f| f.path == "data/workshop.json")
                {
                    workshop
                        .append(registry.manifest(&id).unwrap(), *file, &registry)
                        .map_err(|reason| LoadError::Workshop { pack: id, reason })?;
                }
            }
        }
        catalog
            .validate_bindings(&registry)
            .map_err(LoadError::World)?;
        let permissions = self.next_permissions(&lock, &registry)?;
        *self = Self {
            lock,
            registry,
            layers,
            catalog,
            workshop,
            scripts,
            permissions,
        };
        Ok(())
    }
}

fn validate<'a>(item: &Candidate<'a>) -> Result<Vec<Source<'a>>, LoadError> {
    let pack = &item.manifest;
    let mut paths = BTreeSet::new();
    let mut blocks = Vec::new();
    for &file in item.record.files {
        let allowed = match (&pack.kind, file.path) {
            (Kind::Mod { .. }, "data/worldgen.json" | "data/workshop.json")
            | (Kind::Mod { .. } | Kind::Resource {}, "assets/textures.json")
            | (Kind::Mod { .. } | Kind::Modpack {}, "config.json")
            | (Kind::Shader { .. }, "effects.json") => true,
            (Kind::Mod { .. }, path)
                if path
                    .strip_prefix("data/blocks/")
                    .and_then(|s| s.strip_suffix(".json"))
                    .is_some_and(valid_name) =>
            {
                blocks.push(file);
                true
            }
            _ => false,
        };
        if !allowed || !paths.insert(file.path) {
            return Err(LoadError::InvalidFile {
                pack: pack.id.clone(),
                path: file.path.into(),
            });
        }
    }
    Ok(blocks)
}
