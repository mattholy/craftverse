//! Official recipes use the same registration path as host-approved data packs.
use craftverse_engine::terrain::dimensions::Catalog;

pub const OFFICIAL: (&str, &str) = ("craftverse", include_str!("../world.json"));

pub fn catalog() -> Catalog {
    Catalog::freeze([OFFICIAL]).expect("invalid bundled world definitions")
}

#[cfg(target_arch = "wasm32")]
mod browser;

use craftverse_engine::registry::Source;

const FILES: &[Source<'static>] = include!(concat!(env!("OUT_DIR"), "/blocks.rs"));

/// Supply the host-verified digest of the bundled content when mixing in extensions.
pub fn official_package(digest: &str) -> craftverse_engine::packs::Package<'_> {
    craftverse_engine::packs::Package {
        source: "builtin:craftverse",
        digest,
        manifest: include_str!("../manifest.json"),
        files: FILES,
    }
}

/// Default selection for the prototype host. The definitions still pass through Active.
pub fn default_workshop() -> (craftverse_engine::workshop::Workshop, &'static str) {
    let mut active = craftverse_engine::packs::Active::default();
    active
        .activate(
            &[official_package("embedded")],
            &std::collections::BTreeMap::from([(OFFICIAL.0.into(), "*".into())]),
        )
        .expect("invalid built-in package");
    (active.into_workshop(), "craftverse:start:starter")
}
