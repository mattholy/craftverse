//! World-local player permissions. Do not serialize grants into package locks,
//! saves or script state. A host uses one Active per world and authenticates
//! the player before passing the full network key.
use super::{Active, LoadError, Lock, Locked};
use crate::{
    network::Key,
    registry::{RegistrationError, Registry, StableId, valid_package_id},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Permissions = BTreeMap<StableId, BTreeSet<Key>>;

impl Active {
    pub(super) fn next_permissions(
        &self,
        lock: &Lock,
        registry: &Registry,
    ) -> Result<Permissions, LoadError> {
        let mut next = Permissions::new();
        for owner in &lock.packages {
            let Some(names) = registry
                .manifest(&owner.id)
                .and_then(|m| m.permission.as_ref())
            else {
                continue;
            };
            let unchanged = self.lock().packages.contains(owner);
            for name in names {
                let id = StableId::new(&owner.id, "permission", name).map_err(|reason| {
                    LoadError::Register(RegistrationError::new(&owner.source, reason))
                })?;
                let grants = self.permissions.get(&id).filter(|_| unchanged);
                next.insert(id, grants.cloned().unwrap_or_default());
            }
        }
        Ok(next)
    }

    /// Full IDs declared by the current world selection, including ungranted ones.
    pub fn permission_ids(&self) -> impl Iterator<Item = &StableId> {
        self.permissions.keys()
    }

    fn permission_id(&self, owner: &Locked, local: &str) -> Option<StableId> {
        if !valid_package_id(local) || !self.lock().packages.contains(owner) {
            return None;
        }
        StableId::new(&owner.id, "permission", local).ok()
    }

    /// A missing identity, stale package lock or undeclared name always denies.
    pub fn has_permission(&self, player: Option<Key>, owner: &Locked, local: &str) -> bool {
        player.is_some_and(|key| {
            self.permission_id(owner, local)
                .and_then(|id| self.permissions.get(&id))
                .is_some_and(|grants| grants.contains(&key))
        })
    }

    /// Host-only. Returns true when a new grant was added.
    pub fn grant_permission(&mut self, player: Key, owner: &Locked, local: &str) -> bool {
        self.permission_id(owner, local)
            .and_then(|id| self.permissions.get_mut(&id))
            .is_some_and(|grants| grants.insert(player))
    }

    /// Host-only. Returns true when an existing grant was removed.
    pub fn revoke_permission(&mut self, player: Key, owner: &Locked, local: &str) -> bool {
        self.permission_id(owner, local)
            .and_then(|id| self.permissions.get_mut(&id))
            .is_some_and(|grants| grants.remove(&player))
    }
}
