//! Official recipes use the same registration path as host-approved data packs.
use craftverse_engine::terrain::dimensions::Catalog;

pub const OFFICIAL: (&str, &str) = ("craftverse", include_str!("../world.json"));

pub fn catalog() -> Catalog {
    Catalog::freeze([OFFICIAL]).expect("invalid bundled world definitions")
}

#[cfg(target_arch = "wasm32")]
mod browser;
