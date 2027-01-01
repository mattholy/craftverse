//! Compatibility is derived locally. Peers never supply registries, package bytes or paths.
use super::*;
use craftverse_engine::network::VERSION;
use sha2::{Digest, Sha256};

fn resolve(selection: &str) -> Option<(Active, Game, [u8; 66])> {
    let selection = serde_json::from_str::<config::Selection>(selection).ok()?;
    let root = selection.root.clone();
    let (active, game) = selection.load()?;
    let lock = serde_json::to_vec(&(root, active.lock())).ok()?;
    let slots = active
        .registry()
        .state_slots(&game.material_order)
        .map(|(id, block, props, _)| (id.index(), &block.id, props))
        .collect::<Vec<_>>();
    let mut bytes = [0; 66];
    bytes[..2].copy_from_slice(&VERSION.to_be_bytes());
    bytes[2..34].copy_from_slice(&Sha256::digest(lock));
    bytes[34..].copy_from_slice(&Sha256::digest(serde_json::to_vec(&slots).ok()?));
    Some((active, game, bytes))
}

impl Play {
    pub fn open_host(seed: u64, creative: bool, selection: &str) -> Option<(Self, [u8; 66])> {
        let (active, game, catalog) = resolve(selection)?;
        Some((Self::start(seed, creative, active, game)?, catalog))
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// No world creation, storage access or seed required on a joining client.
    pub fn network_catalog(selection: &str) -> Option<Vec<u8>> {
        resolve(selection).map(|(_, _, catalog)| catalog.to_vec())
    }
}
