use craftverse_content::catalog;
use craftverse_engine::{
    coords::Block,
    terrain::{
        Generator, Material,
        dimensions::{Catalog, Habitat, Realm},
    },
};
fn world(c: &Catalog) -> Realm<'_> {
    Realm::new(
        "test:save:one".to_string().try_into().unwrap(),
        c,
        "craftverse:template:standard",
        Generator::new(42),
    )
    .unwrap()
}
#[test]
fn vertical_habitats_and_surface_agree() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    let floor = d.surface(36000, 0).unwrap();
    assert_eq!(floor.environment.habitat, Habitat::Seafloor);
    let fine = d.sample(floor.at).unwrap();
    assert_eq!(fine.material, floor.material);
    assert_eq!(fine.biome.unwrap().id, floor.biome.unwrap().id);
    for y in floor.at.0[1] + 1..=0 {
        let water = d.sample(Block([36000, y, 0])).unwrap();
        assert_eq!(water.environment.habitat, Habitat::Ocean);
        assert_eq!(water.material, Some(Material::Water));
        assert_ne!(water.biome.unwrap().id, floor.biome.unwrap().id);
    }
    let cave = (-1024..floor.at.0[1])
        .map(|y| d.sample(Block([36000, y, 0])).unwrap())
        .find(|s| s.environment.habitat == Habitat::Cave)
        .unwrap();
    assert!(cave.material.is_none() && cave.biome.is_some());
    println!("column x=36000 floor={:?} cave={:?}", floor.at, cave.at);
}

#[test]
fn adjacent_vertical_sections_match_single_cells() {
    use craftverse_engine::{
        coords::Section,
        registry::{Registry, StableId},
        world::Voxel,
    };
    let names: Vec<_> = (0..64)
        .map(|i| StableId::try_from(format!("test:block:m{i}")).unwrap())
        .collect();
    let (_, ids) = Registry::default().palette(&names).unwrap();
    let map = |m: Material| Voxel {
        id: ids[m as usize],
        state: None,
        opaque: m != Material::Water,
    };
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    for sy in [-39, -40, -41, -42] {
        let section = Section([2250, sy, 0]);
        let data = d.section(section, map).unwrap();
        for y in sy * 16..sy * 16 + 16 {
            for x in 36000..36016 {
                let at = Block([x, y, 0]);
                assert_eq!(
                    data.get(at.split().1),
                    d.sample(at).unwrap().material.map(map)
                );
            }
        }
    }
}

#[test]
fn temperate_cold_and_mountains() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    let mut missing = std::collections::BTreeSet::from([
        "grassland",
        "sunfield",
        "silverwood",
        "tall_silverwood",
        "rose_grove",
        "blossom",
        "woodland",
        "shade",
        "lightwell",
        "ghostwood",
        "snowplain",
        "ice_spires",
        "frostpine",
        "needlewood",
        "elder_pine",
        "elder_fir",
        "wind_stone",
        "wind_gravel",
        "wind_forest",
        "upland",
        "cloudgrove",
        "scree",
        "snow_slope",
        "ice_crown",
        "sawtooth",
    ]);
    for z in (-16000..16000).step_by(160) {
        for x in (-16000..16000).step_by(160) {
            let s = d.surface(x, z).unwrap();
            if let Some(b) = s.biome {
                let id = b.id.name();
                if missing.remove(id) {
                    assert_eq!(s.material, b.surface);
                    assert_eq!(d.sample(s.at).unwrap().biome.unwrap().id, b.id);
                    println!("{} {:?} {:?}", id, s.at, s.material);
                    if missing.is_empty() {
                        return;
                    }
                }
            }
        }
    }
    panic!("missing {missing:?}");
}

#[test]
fn snow_and_ice_require_cold_surface_air_in_the_standard_overworld() {
    let catalog = catalog();
    let mut land = 0;
    let mut snow = [0; 2];
    for seed in [42, 43, 44] {
        let world = Realm::new(
            "test:save:thermal".to_owned().try_into().unwrap(),
            &catalog,
            "craftverse:template:standard",
            Generator::new(seed),
        )
        .unwrap();
        let d = world.get("craftverse:world:overworld").unwrap();
        let settings = d.definition();
        let g = Generator::new(seed)
            .with_wild(settings.wild)
            .with_foothills(settings.foothills)
            .and_then(|g| g.with_highlands(settings.highlands))
            .unwrap();
        for z in (-24000..24000).step_by(192) {
            for x in (-24000..24000).step_by(192) {
                let s = d.exposed(x, z).unwrap();
                let c = g.column(x, z);
                if c.marine.is_some() {
                    continue;
                }
                let e = s.environment;
                let biome = s.biome.unwrap();
                assert_eq!(e.temperature, c.climate.temperature);
                assert!(c.height <= 2576);
                assert!(c.climate.tree_line < c.climate.snow_line);
                land += 1;
                let top = biome.paint.as_ref().unwrap().top.as_str();
                if matches!(top, "craftverse:block:snow_block" | "craftverse:block:ice") {
                    assert!(e.temperature <= 0, "{seed} {:?} {e:?} {top}", s.at);
                    snow[usize::from(c.height >= c.climate.tree_line)] += 1;
                }
                if e.habitat == Habitat::Land {
                    assert_ne!(top, "craftverse:block:calcite");
                }
            }
        }
    }
    eprintln!("non-marine samples={land}, frozen below/above treeline={snow:?}");
    assert!(snow.iter().all(|&n| n > 0));
}

#[test]
fn registered_surface_follows_the_natural_mountain_profile() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    let g = Generator::new(42)
        .with_wild(d.definition().wild)
        .with_foothills(d.definition().foothills)
        .and_then(|g| g.with_highlands(d.definition().highlands))
        .unwrap();
    for x in 16843..=19743 {
        assert_eq!(
            d.surface(x, 5046).unwrap().at.0[1],
            g.column(x, 5046).height
        );
    }
    assert_eq!(d.surface(16843, 5046).unwrap().at.0[1], 2531);
}

#[test]
fn dry_tropical_and_island() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    let mut missing = std::collections::BTreeSet::from([
        "dunes",
        "salt_dunes",
        "red_steps",
        "canyon",
        "mesa_grove",
        "savanna",
        "high_savanna",
        "thorn_scab",
        "rainforest",
        "cane_forest",
        "jungle_edge",
        "spore_isle",
    ]);
    for z in (-16000..13000).step_by(160) {
        for x in (-16000..36600).step_by(160) {
            let s = d.surface(x, z).unwrap();
            if let Some(b) = s.biome {
                let id = b.id.name();
                if missing.remove(id) {
                    assert_eq!(s.material, b.surface);
                    assert_eq!(d.sample(s.at).unwrap().biome.unwrap().id, b.id);
                    println!("{} {:?} {:?}", id, s.at, s.material);
                    if missing.is_empty() {
                        return;
                    }
                }
            }
        }
    }
    panic!("missing {missing:?}");
}

#[test]
fn terrace_strata_and_surface_transition() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    let mut profile = Vec::new();
    for x in -6664..=-6472 {
        let s = d.surface(x, -17861).unwrap();
        profile.push(s.at.0[1]);
    }
    assert!(profile.windows(2).all(|p| p[0].abs_diff(p[1]) <= 3));
    let terrace = d.surface(-6352, -17888).unwrap();
    assert_eq!(terrace.environment.habitat, Habitat::Mesa);
    let Block([x, top, z]) = terrace.at;
    let layers: Vec<_> = (top - 24..top - 4)
        .map(|y| d.sample(Block([x, y, z])).unwrap().material)
        .collect();
    assert!(layers.contains(&Some(Material::Clay)) && layers.contains(&Some(Material::RedStone)));
}

#[test]
fn waterfront_and_thermal_zones() {
    use craftverse_engine::terrain::Channel;
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    let mut missing = std::collections::BTreeSet::from([
        "ice_run",
        "run",
        "basin_lake",
        "marsh",
        "sandbar",
        "snowstrand",
        "tidal_grove",
        "rockstrand",
        "spore_shore",
        "pack_ice",
        "drift_ice",
        "deep_pack_ice",
        "cold",
        "deep_cold",
        "bluewater",
        "deep_bluewater",
        "mild",
        "deep_mild",
        "warm",
        "deep_warm",
    ]);
    let g = Generator::new(42)
        .with_wild(d.definition().wild)
        .with_foothills(d.definition().foothills)
        .and_then(|g| g.with_highlands(d.definition().highlands))
        .unwrap();
    let mut visit = |x, z| {
        let col = g.column(x, z);
        let at = Block([x, col.water.unwrap_or(col.height), z]);
        let s = d.sample(at).unwrap();
        let b = s.biome.unwrap();
        let id = b.id.name();
        if missing.remove(id) {
            println!("{} {:?} {:?}", id, s.at, s.material);
            assert_eq!(s.material, b.surface);
            if s.material == Some(Material::Ice) && col.water.is_some() {
                assert_eq!(
                    d.sample(Block([x, at.0[1] - 1, z])).unwrap().material,
                    Some(Material::Water)
                );
            }
        }
    };
    for z in (-32000..32000).step_by(128) {
        for x in (20000..40000).step_by(128) {
            visit(x, z);
        }
    }
    for i in -2..=2 {
        for j in -2..=2 {
            if let Some(p) = g.range_plan(i, j) {
                for v in p.reach(Channel::Main).step_by(64) {
                    let [x, z] = p.river_point(Channel::Main, v).unwrap();
                    visit(x, z);
                    visit(x + 32, z);
                }
            }
        }
    }
    assert!(missing.is_empty(), "missing {missing:?}");
}

#[test]
fn cave_lining_follows_cavity_not_column() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:overworld").unwrap();
    let mut missing =
        std::collections::BTreeSet::from(["sulfur", "hush", "rime", "fern", "stonelace"]);
    for x in (0..1024).step_by(17) {
        let top = d.surface(x, 0).unwrap();
        for y in -1023..top.at.0[1] - 8 {
            let s = d.sample(Block([x, y, 0])).unwrap();
            if s.environment.habitat != Habitat::Cave {
                continue;
            }
            let b = s.biome.unwrap();
            let floor = d.sample(Block([x, y - 1, 0])).unwrap();
            if floor.material != b.surface {
                continue;
            }
            assert_ne!(b.id, top.biome.unwrap().id);
            assert!(s.material.is_none() && s.environment.depth >= 8);
            let id = b.id.name();
            if missing.remove(id) {
                println!("{id} {:?} {:?}", s.at, s.environment);
            }
            if missing.is_empty() {
                return;
            }
        }
    }
    panic!("missing {missing:?}");
}

#[test]
fn depths_have_a_roof_lava_shelves_and_dry_entry() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:nether").unwrap();
    assert!(!d.definition().precipitation);
    let mut missing = std::collections::BTreeSet::from([
        "basalt_deltas",
        "crimson_forest",
        "nether_wastes",
        "soul_sand_valley",
        "warped_forest",
    ]);
    let (mut lava, mut shelf) = (false, false);
    for x in (-4096..4096).step_by(16) {
        let s = d.surface(x, 0).unwrap();
        let b = s.biome.unwrap();
        let id = b.id.name();
        if s.at.0[1] > 0 && s.material == b.surface && missing.remove(id) {
            println!("{} {:?}", id, s.at);
        }
        let material = |y| d.sample(Block([x, y, 0])).unwrap().material;
        assert_eq!(s.material, material(s.at.0[1]));
        let climate = b.cavern.unwrap();
        let c = d.cavern_column(x, 0);
        let base = c.material(c.floor);
        assert!(
            base == b.surface
                || base == climate.patch
                || base == climate.shore
                || base == Some(Material::CavernRock)
        );
        if let Some(ore) = s.mineral {
            assert_eq!(s.material, Some(Material::Ore));
            assert!(s.surface_paint().is_none());
            assert!(matches!(base, Some(Material::Ash | Material::CavernRock)));
            assert!(matches!(
                ore.name(),
                "nether_gold_ore" | "nether_quartz_ore"
            ));
        } else {
            assert_eq!(s.material, base);
        }
        assert_eq!(material(-512), Some(Material::Bedrock));
        assert_eq!(material(1535), Some(Material::Bedrock));
        assert!(d.sample(Block([x, -513, 0])).is_none());
        assert!(d.sample(Block([x, 1536, 0])).is_none());
        if s.at.0[1] < 0 {
            assert_eq!(material(0), Some(Material::Lava));
            lava |= material(1).is_none();
        }
        shelf |= c.spans().any(|(lo, hi, _)| {
            lo > 0
                && c.material(lo - 1).is_none()
                && hi < 1400
                && c.spans()
                    .any(|(next, _, _)| next > hi + 2 && c.material(next - 1).is_none())
        });
    }
    assert!(missing.is_empty() && lava && shelf);
    let at = d.safe_entry().unwrap();
    println!("depths entry {at:?}");
    assert!(at.0[1] > 0 && d.sample(at).unwrap().material.is_none());
}

#[test]
fn islands_have_void_gaps_and_a_safe_core() {
    let c = catalog();
    let w = world(&c);
    let d = w.get("craftverse:world:end").unwrap();
    let mut missing =
        std::collections::BTreeSet::from(["core", "satellite", "high_table", "apron", "rim"]);
    for x in (-8192..8192).step_by(8) {
        if let Some(s) = d.surface(x, 0) {
            let b = s.biome.unwrap();
            let id = b.id.name();
            if missing.remove(id) {
                println!("{} {:?}", id, s.at);
            }
            assert_eq!(s.material, b.surface);
            assert_eq!(d.sample(Block([x, -512, 0])).unwrap().material, None);
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(d.definition().bounds, [-512, 512]);
    assert_eq!(d.surface(0, 0).unwrap().at, Block([0, 0, 0]));
    for y in -512..512 {
        let gap = d.sample(Block([384, y, 0])).unwrap();
        assert!(gap.biome.is_none() && gap.material.is_none());
    }
    let at = d.safe_entry().unwrap();
    println!("frontier entry {at:?}");
    assert_eq!(
        d.sample(at).unwrap().biome.unwrap().id.as_str(),
        "craftverse:biome:core"
    );
}

#[test]
fn blank_preset_is_separate() {
    let c = catalog();
    let w = Realm::new(
        "test:save:blank".to_string().try_into().unwrap(),
        &c,
        "craftverse:template:blank",
        Generator::new(42),
    )
    .unwrap();
    let d = w.get("craftverse:world:canvas").unwrap();
    assert!(d.safe_entry().is_none());
    for y in -256..1024 {
        let s = d.sample(Block([0, y, 0])).unwrap();
        assert!(s.material.is_none());
        assert_eq!(s.biome.unwrap().id.as_str(), "craftverse:biome:blank");
    }
}

#[test]
fn cold_ridge_has_connected_snow_and_exposed_crags() {
    let c = catalog();
    let w = Realm::new(
        "local:save:ridge".to_string().try_into().unwrap(),
        &c,
        "craftverse:template:standard",
        Generator::new(2027),
    )
    .unwrap();
    let d = w.get("craftverse:world:overworld").unwrap();
    let settings = d.definition();
    let g = Generator::new(2027)
        .with_wild(settings.wild)
        .with_foothills(settings.foothills)
        .unwrap()
        .with_highlands(settings.highlands)
        .unwrap();
    let (mut snowy, mut bare, mut longest) = (0, 0, 0);
    for z in (808..=4808).step_by(80) {
        let mut run = 0;
        for x in (-16111..=-12111).step_by(80) {
            let s = d.surface(x, z).unwrap();
            let p = s.biome.unwrap().paint.as_ref().unwrap();
            let ice = s.at.0[1] >= 1400
                && matches!(
                    p.steep_top(&g, x, z).unwrap_or(&p.top).as_str(),
                    "craftverse:block:snow_block" | "craftverse:block:ice"
                );
            if ice {
                assert!(s.environment.temperature <= 0);
                run += 1;
                longest = longest.max(run);
                snowy += 1;
            } else {
                run = 0;
                bare += usize::from(s.at.0[1] >= 1400);
            }
        }
    }
    assert!(
        snowy > 120 && bare > 5 && longest >= 8,
        "{snowy} {bare} {longest}"
    );
}
