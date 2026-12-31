//! Official recipes use the same registration path as host-approved data packs.
use craftverse_engine::terrain::dimensions::Catalog;

pub const OFFICIAL: (&str, &str) = ("craftverse", include_str!("../world.json"));

pub fn catalog() -> Catalog {
    Catalog::freeze([OFFICIAL]).expect("invalid bundled world definitions")
}

#[cfg(target_arch = "wasm32")]
mod browser;

macro_rules! block {
    ($name:literal) => {
        craftverse_engine::registry::Source {
            path: concat!("data/blocks/", $name, ".json"),
            json: include_str!(concat!("../data/blocks/", $name, ".json")),
        }
    };
}

/// Supply the host-verified digest of the bundled content when mixing in extensions.
pub fn official_package(digest: &str) -> craftverse_engine::packs::Package<'_> {
    craftverse_engine::packs::Package {
        source: "builtin:craftverse",
        digest,
        manifest: include_str!("../manifest.json"),
        files: &[
            craftverse_engine::registry::Source {
                path: "data/worldgen.json",
                json: OFFICIAL.1,
            },
            craftverse_engine::registry::Source {
                path: "data/workshop.json",
                json: include_str!("../data/workshop.json"),
            },
            block!("grass"),
            block!("furnace"),
            block!("hopper"),
            block!("chest"),
            block!("redstone_torch"),
            block!("repeater"),
            block!("lever"),
            block!("redstone_lamp"),
            block!("oak_door"),
            block!("redstone_wire"),
            block!("stone_button"),
            block!("wheat"),
            block!("barrel"),
            block!("rock"),
            block!("soil"),
            block!("sand"),
            block!("snow"),
            block!("cedar"),
            block!("leaves"),
            block!("brick"),
            block!("lamp"),
            block!("slate"),
            block!("water"),
            block!("ice"),
            block!("lava"),
            block!("gravel"),
            block!("clay"),
            block!("moss_block"),
            block!("basalt"),
            block!("calcite"),
            block!("amethyst_block"),
            block!("podzol"),
            block!("mycelium"),
            block!("netherrack"),
            block!("soul_sand"),
            block!("end_stone"),
            block!("red_sandstone"),
        ],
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
    (active.into_workshop(), "craftverse:starter")
}
