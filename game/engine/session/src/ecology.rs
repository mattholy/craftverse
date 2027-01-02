mod marine;
use super::*;
use craftverse_engine::terrain::dimensions::{Dimension, Paint, Sample};
impl Play {
    pub(super) fn sampler(&self) -> Option<Dimension<'_>> {
        if !self.painted && !self.game.layers.caves && self.is_terrain() {
            return None;
        }
        let spec = self
            .catalog
            .template(self.game.template.as_str())?
            .instances
            .iter()
            .find(|i| i.id == self.instance)?;
        self.catalog.sampler(spec, self.generator)
    }
    pub(super) fn relief_material(&self, d: &Dimension<'_>, m: Material) -> usize {
        let layers = &self.game.layers;
        let fallback = match m {
            Material::Lava => &layers.liquid,
            Material::Bedrock | Material::CavernRock | Material::Basalt | Material::Starstone => {
                &layers.base
            }
            _ => &layers.top,
        };
        let id = d
            .definition()
            .materials
            .iter()
            .chain(&layers.surfaces)
            .find(|(kind, _)| *kind == m)
            .map_or(fallback, |(_, id)| id);
        self.materials.initial[id]
    }

    // Paint applies to the main floor only. Veins resolve to a package block
    // directly, even when the same material slot hosts several different ores.
    pub(super) fn relief_block(
        &self,
        d: &Dimension<'_>,
        s: &Sample<'_>,
        primary: bool,
    ) -> Option<usize> {
        let m = s.material?;
        let paint = primary.then(|| s.surface_paint()).flatten();
        Some(
            if let Some(id) = s.mineral.or_else(|| paint.map(|p| &p.top)) {
                self.materials.initial[id]
            } else {
                self.relief_material(d, m)
            },
        )
    }

    // Floor, exposed height, floor block, plant, deposit, fluid, cover.
    pub(super) fn column_data(&self, d: Option<&Dimension<'_>>, x: i64, z: i64) -> [i32; 7] {
        self.column_profile(d, x, z).0
    }
    pub(super) fn column_profile(
        &self,
        d: Option<&Dimension<'_>>,
        x: i64,
        z: i64,
    ) -> ([i32; 7], Option<i64>) {
        let mut bottom = None;
        let liquid = self.materials.liquid;
        let mut cover = liquid;
        let (h, wet, base, paint, fluid) = if self.is_terrain() {
            let c = self.generator.column(x, z);
            let mut floor = d
                .and_then(|d| d.ground(Block([x, c.height, z]), c).biome)
                .and_then(|b| b.paint.as_ref());
            let base = floor.map_or_else(
                || self.surface(c.surface),
                |p| {
                    let bed = c.marine.and_then(|sea| {
                        p.marine_top(&self.generator, x, z, c.water? - c.height, sea.surface)
                    });
                    self.materials.initial[bed.unwrap_or(&p.top)]
                },
            );
            if let (Some(d), Some(y)) = (d, c.water)
                && let Some(p) = d
                    .ground(Block([x, y, z]), c)
                    .biome
                    .and_then(|b| b.paint.as_ref())
            {
                cover = self.materials.initial[&p.top];
                floor = Some(p);
            }
            (c.height, c.water, base, floor, liquid)
        } else {
            let d = d.unwrap();
            let Some((s, base)) = d.surface_profile(x, z) else {
                return ([i32::MIN, i32::MIN, 0, -1, -1, 0, 0], None);
            };
            bottom = base;
            let h = s.at.0[1];
            let p = s.surface_paint();
            let top = self.relief_block(d, &s, true).expect("solid surface");
            let wet = d.definition().lava_level.filter(|&y| y > h);
            if wet.is_some() {
                cover = self.relief_material(d, Material::Lava);
            }
            (h, wet, top, p, cover)
        };
        let mut data = [
            h as i32,
            wet.unwrap_or(h) as i32,
            base as i32,
            -1,
            -1,
            fluid as i32,
            cover as i32,
        ];
        if let Some(paint) = paint {
            let steep = if wet.is_none() && self.is_terrain() {
                paint.steep_top(&self.generator, x, z)
            } else {
                None
            };
            if let Some(id) = steep {
                data[2] = self.materials.initial[id] as i32;
            }
            let Paint { plant, ore, .. } = paint;
            for (slot, rule) in [(3, plant), (4, ore)] {
                if let Some((id, n)) = rule
                    && self
                        .generator
                        .draw(930 + slot as u64, x, z)
                        .is_multiple_of(u64::from(n.get()))
                    && (slot != 3
                        || (steep.is_none()
                            && wet.is_none()
                            && ChunkPos::from(Block([x, h, z])) != self.home))
                {
                    data[slot] = self.materials.initial[id] as i32;
                }
            }
            if data[3] < 0
                && wet.is_none()
                && steep.is_none()
                && ChunkPos::from(Block([x, h, z])) != self.home
            {
                for (i, (id, n)) in paint.understory.iter().enumerate() {
                    let domain = 1200 + i as u64 * 2;
                    if self
                        .generator
                        .draw(domain, x, z)
                        .is_multiple_of(u64::from(n.get()))
                        && self.generator.patch_density(domain + 1, x, z, 19) > 0.12
                    {
                        data[3] = self.materials.initial[id] as i32;
                        break;
                    }
                }
            }
        }
        (data, bottom)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::{Value, json};
    pub(crate) fn selection() -> Value {
        macro_rules! src {
            ($path:literal) => {
                include_str!(concat!("../../../../tests/fixtures/packs/", $path))
            };
        }
        json!({"root":"shoal","roots":{"shoal":"*","dune":"*"},"packages":[
        {"manifest":src!("shoal/manifest.json"),"digest":"shoal","game":src!("shoal/game.json"),"files":{
        "data/workshop.json":src!("shoal/data/workshop.json"),"data/worldgen.json":src!("shoal/data/worldgen.json"),
        "data/blocks/crust.json":src!("shoal/data/blocks/crust.json"),"data/blocks/brine.json":src!("shoal/data/blocks/brine.json"),
        "data/blocks/compactor.json":src!("shoal/data/blocks/compactor.json"),
        "data/blocks/duct.json":src!("shoal/data/blocks/duct.json"),
        "data/blocks/crate.json":src!("shoal/data/blocks/crate.json"),
        "data/blocks/inverse.json":src!("shoal/data/blocks/inverse.json"),
        "data/blocks/delay.json":src!("shoal/data/blocks/delay.json"),
        "data/blocks/latch.json":src!("shoal/data/blocks/latch.json"),
        "data/blocks/beacon.json":src!("shoal/data/blocks/beacon.json"),
        "data/blocks/sluice.json":src!("shoal/data/blocks/sluice.json"),
        "data/blocks/strand.json":src!("shoal/data/blocks/strand.json"),
        "data/blocks/key.json":src!("shoal/data/blocks/key.json"),
        "data/blocks/carrots.json":src!("shoal/data/blocks/carrots.json"),"data/blocks/salt_brick.json":src!("shoal/data/blocks/salt_brick.json")
        }},
        {"manifest":src!("dune/manifest.json"),"digest":"dune","files":{"data/worldgen.json":src!("dune/data/worldgen.json"),"data/blocks/ripple.json":src!("dune/data/blocks/ripple.json")}}
        ]})
    }
    #[test]
    fn foothills_follow_the_root_dimension_and_reject_invalid_settings() {
        let mut s = selection();
        let open = |s: &Value| Play::open(42, true, &s.to_string());
        let mut p = open(&s).unwrap();
        let before = p.generator;
        assert_eq!(before, before.with_foothills(24).unwrap());
        let path = "data/worldgen.json";
        let mut pack: Value =
            serde_json::from_str(s["packages"][0]["files"][path].as_str().unwrap()).unwrap();
        pack["dimensions"][0]["foothills"] = json!(0);
        s["packages"][0]["files"][path] = json!(pack.to_string());
        let baseline = open(&s).unwrap();
        let point = (0..32)
            .map(|i| (-1700 + i * 17, -1016))
            .find(|&(x, z)| {
                p.column_data(p.sampler().as_ref(), x, z)[0]
                    != baseline.column_data(baseline.sampler().as_ref(), x, z)[0]
            })
            .unwrap();
        let height = |p: &Play| p.column_data(p.sampler().as_ref(), point.0, point.1)[0];
        let y = height(&p);
        assert_eq!(
            p.command(p.epoch(), r#"{"travel":"shoal:world:clouds"}"#),
            "ok"
        );
        assert_eq!(
            p.command(p.epoch(), r#"{"travel":"shoal:world:inlet"}"#),
            "ok"
        );
        assert_eq!(height(&p), y);
        assert_eq!(height(&open(&selection()).unwrap()), y);
        for (idx, bad) in [(0, json!(65)), (0, json!(1.5)), (1, json!(16))] {
            let mut invalid = pack.clone();
            invalid["dimensions"][idx]["foothills"] = bad;
            s["packages"][0]["files"][path] = json!(invalid.to_string());
            assert!(open(&s).is_none());
        }
    }

    #[test]
    fn slopes_change_the_generated_cover_without_raising_the_floor() {
        let mut s = selection();
        let file = &mut s["packages"][1]["files"]["data/worldgen.json"];
        let mut pack: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
        pack["biomes"][0]["paint"]["plant"][1] = json!(1);
        *file = json!(pack.to_string());
        let p = Play::open(42, true, &s.to_string()).unwrap();
        let sampler = p.sampler();
        let [x, z] = (0..8)
            .find_map(|i| p.generator.range_plan(i, 0))
            .unwrap()
            .summit;
        let mut seen = [false; 2];
        for u in (x..x + 2900).filter(|v| v.rem_euclid(SIDE) == 0) {
            let pos = ChunkPos(u.div_euclid(SIDE), z.div_euclid(SIDE));
            if !p.fragments(pos).is_empty() {
                continue;
            }
            let h = |a, b| p.generator.column(a, b).height;
            let slope =
                ((h(u + 4, z) - h(u - 4, z)) as f64).hypot((h(u, z + 4) - h(u, z - 4)) as f64) / 8.;
            // The reference uses rounded voxel heights. Stay clear of the
            // transition band when comparing against the continuous field.
            if (slope - 0.75).abs() < 0.18 {
                continue;
            }
            let steep = slope >= 0.75;
            if seen[steep as usize] {
                continue;
            }
            let col = p.column_data(sampler.as_ref(), u, z);
            assert_eq!(i64::from(col[0]), h(u, z));
            assert_eq!(col[3] < 0, steep);
            let (section, local) = Block([u, h(u, z), z]).split();
            let sections = p.sections(pos, &p.columns(pos));
            let cell = sections[&section.0[1]].get(local).unwrap();
            assert_eq!(
                p.materials.entries[cell.id.index() as usize]
                    .state
                    .id
                    .as_str(),
                if steep {
                    "shoal:block:crust"
                } else {
                    "dune:block:ripple"
                }
            );
            seen[steep as usize] = true;
            if seen == [true; 2] {
                break;
            }
        }
        assert_eq!(seen, [true; 2]);
    }

    #[test]
    fn alternate_root_can_travel_without_official_instances() {
        let mut s = selection();
        let mut p = Play::open(42, true, &s.to_string()).unwrap();
        assert_eq!(
            p.command(p.epoch(), r#"{"travel":"shoal:world:clouds"}"#),
            "ok"
        );
        assert_eq!(p.instance(), "shoal:world:clouds");
        assert_eq!(
            p.command(p.epoch(), r#"{"travel":"shoal:world:inlet"}"#),
            "ok"
        );
        let mut game: Value =
            serde_json::from_str(s["packages"][0]["game"].as_str().unwrap()).unwrap();
        game["travel"][1] = json!("shoal:world:missing");
        s["packages"][0]["game"] = json!(game.to_string());
        assert!(Play::open(42, true, &s.to_string()).is_none());
    }
    #[test]
    fn third_party_beds_follow_absolute_height_across_chunks() {
        let mut s = selection();
        let path = "data/worldgen.json";
        let mut pack: Value =
            serde_json::from_str(s["packages"][1]["files"][path].as_str().unwrap()).unwrap();
        let paint = &mut pack["biomes"][0]["paint"];
        paint["ore"] = Value::Null;
        paint["structure"] = Value::Null;
        paint["strata"] = json!([["shoal:block:salt_brick", 2], ["dune:block:ripple", 3]]);
        s["packages"][1]["files"][path] = json!(pack.to_string());
        let p = Play::open(42, true, &s.to_string()).unwrap();
        let paint = p
            .catalog
            .biome("dune:biome:ridge")
            .unwrap()
            .paint
            .as_ref()
            .unwrap();
        let expected = |y: i64| {
            if y.rem_euclid(5) < 2 {
                "shoal:block:salt_brick"
            } else {
                "dune:block:ripple"
            }
        };
        for y in -11..12 {
            assert_eq!(paint.stratum(y).unwrap().as_str(), expected(y));
        }
        let [x, z] = (0..8)
            .find_map(|i| p.generator.range_plan(i, 0))
            .unwrap()
            .summit;
        let boundary = (x + 1..x + 2900)
            .find(|&u| {
                paint.steep_top(&p.generator, u, z).is_some()
                    && paint.steep_top(&p.generator, u - 1, z).is_none()
            })
            .unwrap();
        let cx = boundary.div_euclid(SIDE);
        let mut steep = 0;
        for cx in cx - 1..=cx + 1 {
            let pos = ChunkPos(cx, z.div_euclid(SIDE));
            let sections = p.sections(pos, &p.columns(pos));
            for u in cx * SIDE..(cx + 1) * SIDE {
                let h = p.generator.column(u, z).height;
                let exposed = paint.steep_top(&p.generator, u, z).is_some();
                steep += usize::from(exposed);
                for y in h - 5..=h {
                    let (section, local) = Block([u, y, z]).split();
                    let cell = sections[&section.0[1]].get(local).unwrap();
                    let id = p.materials.entries[cell.id.index() as usize]
                        .state
                        .id
                        .as_str();
                    assert_eq!(
                        id,
                        if y == h && !exposed {
                            "dune:block:ripple"
                        } else {
                            expected(y)
                        }
                    );
                }
            }
        }
        assert!((1..3 * SIDE as usize).contains(&steep));
        for invalid in [
            json!([["shoal:block:absent", 2]]),
            json!([["shoal:block:crust", 0]]),
            json!(vec![("shoal:block:crust", 1); 17]),
        ] {
            pack["biomes"][0]["paint"]["strata"] = invalid;
            s["packages"][1]["files"][path] = json!(pack.to_string());
            assert!(Play::open(42, true, &s.to_string()).is_none());
        }
    }

    #[test]
    fn data_only_ground_changes_real_cells_and_rejects_invalid_bindings() {
        let mut s = selection();
        let open = |s: &Value| Play::open(42, true, &s.to_string());
        let mut p = open(&s).unwrap();
        s["packages"].as_array_mut().unwrap().reverse();
        let mut q = open(&s).unwrap();
        assert_eq!(p.recipe(), q.recipe());
        assert_eq!(p.package_lock(), q.package_lock());
        assert!(p.recipe().contains("worldgen"));
        for a in [&mut p, &mut q] {
            let at = a.pick(0., -0.48).unwrap().block;
            let cell = a.world.get(at).unwrap().unwrap();
            assert_eq!(
                a.materials.entries[cell.id.index() as usize]
                    .state
                    .id
                    .as_str(),
                "dune:block:ripple"
            );
            assert!(a.bind_world("local:save:shore"));
            let e = a
                .request_edit(0., -0.48, false, "shoal:item:salt_brick")
                .unwrap();
            assert_eq!(a.commit_edit(&e), "ok");
            assert_eq!(a.world.get(at).unwrap(), None);
        }
        let path = "data/worldgen.json";
        let old: Value =
            serde_json::from_str(s["packages"][0]["files"][path].as_str().unwrap()).unwrap();
        for (pointer, value) in [
            ("/biomes/0/paint/top", json!("dune:block:missing")),
            ("/biomes/0/paint/ore/1", json!(0)),
            ("/biomes/0/paint/steep/0", json!("dune:block:missing")),
            ("/biomes/0/paint/steep/1", json!(0)),
            ("/biomes/0/paint/structure", json!("dune:structure:no")),
            ("/structures/0/parts/0/1/1", json!(70)),
            ("/structures/0/parts/0/2", json!("dune:block:missing")),
        ] {
            let mut bad = old.clone();
            *bad.pointer_mut(pointer).unwrap() = value;
            s["packages"][0]["files"][path] = json!(bad.to_string());
            assert!(open(&s).is_none(), "{pointer}");
        }
    }
}
#[test]
fn fixed_biomes_generate_registered_layers() {
    let p = Play::new(42, true);
    let d = p.sampler().unwrap();
    for (name, x, z, expected) in [
        ("dunes", -12030, -8470, ["sand", "stone"]),
        ("grassland", -12000, -1188, ["grass_block", "stone"]),
        ("woodland", -2790, -386, ["grass_block", "deepslate"]),
        ("snowplain", -11816, 21560, ["snow_block", "stone"]),
    ] {
        let wanted = format!("craftverse:biome:{name}");
        assert_eq!(d.surface(x, z).unwrap().biome.unwrap().id.as_str(), wanted);
        assert!(
            d.surface(x, z)
                .unwrap()
                .biome
                .unwrap()
                .paint
                .as_ref()
                .unwrap()
                .plant
                .is_none()
        );
        let mut seen = [false; 2];
        let ChunkPos(cx, cz) = Block([x, 0, z]).into();
        'area: for i in -2..=2 {
            for j in -2..=2 {
                let pos = ChunkPos(cx + i, cz + j);
                let sections = p.sections(pos, &p.columns(pos));
                for x in pos.0 * SIDE..pos.0 * SIDE + SIDE {
                    for z in pos.1 * SIDE..pos.1 * SIDE + SIDE {
                        let Some(s) = d.surface(x, z) else { continue };
                        if s.biome.is_none_or(|b| b.id.as_str() != wanted) {
                            continue;
                        }
                        for (k, h) in [0, -2].into_iter().enumerate() {
                            let (sect, local) = Block([x, s.at.0[1] + h, z]).split();
                            if let Some(v) = sections.get(&sect.0[1]).and_then(|s| s.get(local)) {
                                seen[k] |=
                                    p.materials.entries[v.id.index() as usize].state.id.as_str()
                                        == format!("craftverse:block:{}", expected[k]);
                            }
                        }
                        if seen == [true; 2] {
                            break 'area;
                        }
                    }
                }
            }
        }
        assert_eq!(seen, [true; 2], "{name}");
    }
}

impl Play {
    pub(super) fn fragments(&self, pos: ChunkPos) -> BTreeMap<Block, Option<Voxel>> {
        let mut cells = BTreeMap::new();
        if !self.is_terrain() || !self.has_structures || self.instance != self.start_id {
            return cells;
        }
        let Some(d) = self.sampler() else {
            return cells;
        };
        for plan in self.generator.ruins(pos) {
            let Block([x, y, z]) = plan.center();
            // Reject the entire plan if any fragment would cover the protected spawn.
            if [x, z]
                .into_iter()
                .zip([self.home.0, self.home.1])
                .all(|(a, k)| (a - k * SIDE >= -3) && (a - k * SIDE < SIDE + 3))
            {
                continue;
            }
            let Some(s) = d
                .surface(x, z)
                .and_then(|s| s.biome)
                .and_then(|b| b.paint.as_ref())
                .and_then(|p| p.structure.as_ref())
                .and_then(|id| self.catalog.structure(id))
            else {
                continue;
            };
            if s.parts.iter().any(|([_, dy, _], [_, h, _], _)| {
                !self.bounds.heights().contains(&(y + dy))
                    || !self.bounds.heights().contains(&(y + dy + h - 1))
            }) {
                continue;
            }
            for (b, id) in plan.fragment(pos, s) {
                cells.insert(b, id.map(|v| self.voxel(self.materials.initial[v])));
            }
        }
        cells
    }
}

#[test]
fn natural_world_skips_every_structure_candidate() {
    let p = Play::new(42, true);
    assert!(!p.has_structures);
    let mut candidates = 0;
    for x in 204..222 {
        for z in -678..-660 {
            let pos = ChunkPos(x, z);
            candidates += p.generator.ruins(pos).len();
            assert!(p.fragments(pos).is_empty());
        }
    }
    assert!(candidates > 0);
}

#[test]
fn vault_has_a_walkable_stair_and_one_persistent_cache() {
    let (mut p, center) = Play::vault_fixture(false);
    let [x, y, z] = center.0;
    let stair = Block([x - 3, y, z]);
    assert_ne!(ChunkPos::from(center), ChunkPos::from(stair));
    assert!(p.fragments(center.into()).contains_key(&center));
    assert!(p.fragments(stair.into()).contains_key(&stair));
    let entry = Block([x - 4, y + 1, z]);
    p.actor.body = p.game.actor.body(entry).unwrap();
    while p.stream() {}
    assert!(p.bind_world("local:save:explore"));
    for _ in 0..140 {
        let moving = p.actor.body.origin().0.0[0] < x;
        p.step(0., 0., if moving { 100. } else { 0. }, false, false, false);
    }
    assert_eq!(p.actor.body.origin().0, Block([x, y - 3, z]));
    let at = Block([x + 2, y - 3, z]);
    assert_eq!(p.pick(0., -0.48).unwrap().block, at);
    for i in 0..12 {
        p.step(0., 0., 0., false, false, false);
        let req = p.request_edit(0., -0.48, false, "0").unwrap();
        assert_eq!(p.commit_edit(&req), if i == 11 { "ok" } else { "working" });
        assert_eq!(p.commit_edit(&req), "stale");
    }
    assert_eq!(p.items.backpack[0].as_ref().unwrap().count.get(), 3);
    let (mut q, _) = Play::vault_fixture(false);
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert!(q.restore_items(&p.items()));
    assert!(q.restore_player(&p.player()));
    while q.stream() {}
    assert_eq!(q.world.get(at).unwrap(), None);
    assert_eq!(q.items(), p.items());
}

#[test]
fn atlas_witnesses_reach_live_sections() {
    use craftverse_engine::terrain::dimensions::Habitat;
    let mut p = Play::new(42, true);
    let rows: Vec<(StableId, StableId, [i64; 3], String)> =
        serde_json::from_str(include_str!("../../../content/tests/fixtures/atlas.json")).unwrap();
    let mut seen = BTreeSet::new();
    for (instance, id, [x, y, z], variant) in rows {
        if !p.game.travel.contains(&instance) {
            continue;
        }
        if p.instance != instance {
            let d = p.destination(&instance).unwrap();
            p.change_instance(d)
        }
        let d = p.sampler().unwrap();
        let sample = d.sample(Block([x, y, z])).unwrap();
        let biome = sample.biome.unwrap();
        assert_eq!(biome.id, id);
        let paint = biome.paint.as_ref().unwrap();
        let pos = Block([x, y, z]).into();
        let mut h = y;
        let expected = if biome.habitat == Habitat::Seafloor {
            paint.marine_top(
                &p.generator,
                x,
                z,
                i64::from(sample.environment.depth),
                sample.environment.temperature,
            )
        } else {
            paint.steep_top(&p.generator, x, z)
        }
        .unwrap_or(&paint.top);
        let deep = if biome.habitat == Habitat::Cave {
            while d.sample(Block([x, h, z])).unwrap().material.is_none() {
                h -= 1;
            }
            Some(h)
        } else {
            None
        };
        let sections = p.sections_at(pos, &p.columns(pos), deep);
        let get = |h| {
            let (s, l) = Block([x, h, z]).split();
            sections
                .get(&s.0[1])
                .and_then(|v| v.get(l))
                .map(|v| &p.materials.entries[v.id.index() as usize].state.id)
        };
        assert_eq!(
            get(h),
            Some(expected),
            "{id:?} {variant} {x},{h},{z} {:?}",
            sample.environment
        );
        if deep.is_some() {
            assert!(get(h + 1).is_none());
        }
        println!(
            "{} {variant} {x} {h} {z} {} {:?}",
            id.as_str(),
            expected.as_str(),
            sample.environment
        );
        if variant.is_empty() {
            for (rule, offset) in [(&paint.plant, 1), (&paint.ore, -2)] {
                let Some((item, _)) = rule else { continue };
                let mut witness = None;
                'search: for r in 0i64..=96 {
                    for a in -r..=r {
                        for b in -r..=r {
                            if a.abs().max(b.abs()) != r {
                                continue;
                            }
                            let (u, v) = (x + a, z + b);
                            let Some(t) = d.exposed(u, v) else { continue };
                            if t.biome.is_none_or(|b| b.id != id) {
                                continue;
                            }
                            let col = p.column_data(Some(&d), u, v);
                            if col[if offset == 1 { 3 } else { 4 }] < 0 {
                                continue;
                            }
                            let block = Block([u, i64::from(col[0]) + offset, v]);
                            let (s, l) = block.split();
                            let chunk = block.into();
                            if p.sections(chunk, &p.columns(chunk))
                                .get(&s.0[1])
                                .and_then(|s| s.get(l))
                                .is_some_and(|v| {
                                    p.materials.entries[v.id.index() as usize].state.id == *item
                                })
                            {
                                witness = Some(block);
                                break 'search;
                            }
                        }
                    }
                }
                assert!(witness.is_some(), "{id:?} missing {item:?}");
                println!("  {} {:?}", item.as_str(), witness.unwrap().0);
            }
        }
        seen.insert(id);
    }
    assert_eq!(seen.len(), 73);
}

#[test]
fn cave_band_keeps_edits_when_streaming_and_reloading() {
    let mut p = Play::new(42, true);
    let [x, y, z] = [0, -273, 0];
    let floor = Block([x, y - 1, z]);
    p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
    p.rebuild();
    assert!(p.space().overlaps(p.actor.body).unwrap().is_empty());
    assert_eq!(p.pick(0., -1.56).unwrap().block, floor);
    while p.stream() {}
    assert!(p.edit(0., -1.56, false, 0));
    let mut q = Play::new(42, true);
    for k in p.take_regions() {
        assert!(q.restore_region(&k, &p.region(&k).unwrap()));
    }
    assert!(q.restore_player(&p.player()));
    assert_eq!(q.world.get(floor).unwrap(), None);
    for level in [y - 16, y] {
        q.actor.body = q.game.actor.body(Block([x, level, z])).unwrap();
        assert!(q.stream());
        assert_eq!(q.world.get(floor).unwrap(), None);
    }
}

#[test]
fn wild_stream_crosses_a_chunk_seam_and_has_dry_headroom() {
    let p = Play::new(42, true);
    let g = p.generator;
    let y = -21;
    let stream = |x, z| {
        let c = g.column(x, z);
        c.water.is_none()
            && c.height > y + 12
            && g.layer(c, Block([x, y, z])) == Some(Material::Water)
            && (1..=3).all(|dy| g.layer(c, Block([x, y + dy, z])).is_none())
    };
    let (x, z) = (-24..24)
        .find_map(|i| {
            (-128..128)
                .find_map(|z| (stream(i * 16 - 1, z) && stream(i * 16, z)).then_some((i * 16, z)))
        })
        .unwrap();
    for u in [x - 1, x] {
        let pos = Block([u, y, z]).into();
        let sections = p.sections_at(pos, &p.columns(pos), Some(y));
        let at = |dy| {
            let (s, l) = Block([u, y + dy, z]).split();
            sections.get(&s.0[1]).and_then(|d| d.get(l))
        };
        assert_eq!(at(0), Some(p.voxel(p.materials.liquid)));
        assert!(at(1).is_none() && at(2).is_none());
    }
}

#[test]
fn independent_groves_and_ground_cover_are_playable_and_validated() {
    use serde_json::{Value, json};
    let mut s = tests::selection();
    s["roots"] = json!({"shoal":"*"});
    s["packages"].as_array_mut().unwrap().truncate(1);
    let mut game: Value = serde_json::from_str(s["packages"][0]["game"].as_str().unwrap()).unwrap();
    let mut recipe: Value = serde_json::from_str(
        s["packages"][0]["files"]["data/worldgen.json"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    game["spawn"] = json!("land");
    game["layers"]["caves"] = json!(true);
    game["landmarks"][0]["cluster"]["biomes"] = json!(["shoal:biome:flats"]);
    recipe["dimensions"][0]["wild"] = json!(true);
    recipe["dimensions"][0]["veins"] = json!([{"salt":36,"block":"shoal:block:salt_brick","radius":3,"profile":[[-1024,1000],[2048,1000]]}]);
    recipe["biomes"][0]["paint"] =
        json!({"top":"shoal:block:crust","understory":[["shoal:block:salt_brick",2]]});
    let open = |g: &Value, r: &Value| {
        let mut selection = s.clone();
        selection["packages"][0]["game"] = json!(g.to_string());
        selection["packages"][0]["files"]["data/worldgen.json"] = json!(r.to_string());
        Play::open(42, true, &selection.to_string())
    };
    let mut p = open(&game, &recipe).unwrap();
    let salt = p
        .materials
        .initial
        .iter()
        .find(|(id, _)| id.as_str() == "shoal:block:salt_brick")
        .unwrap()
        .1;
    let deep = p.sections_at(p.home, &p.columns(p.home), Some(-320));
    assert!((-336..-304).any(|y| (0..16).any(|z| {
        let (s, l) = Block([p.home.0 * 16 + 7, y, p.home.1 * 16 + z]).split();
        deep.get(&s.0[1]).and_then(|sec| sec.get(l)) == Some(p.voxel(*salt))
    })));
    for (field, value) in [
        ("radius", json!(4)),
        ("profile", json!([[0, 0], [0, 1]])),
        ("block", json!("shoal:block:absent")),
        ("buried", json!(101)),
    ] {
        let mut bad = recipe.clone();
        bad["dimensions"][0]["veins"][0][field] = value;
        assert!(open(&game, &bad).is_none());
    }
    let mut bad = recipe.clone();
    bad["dimensions"][0]["highlands"] = json!({"start":100,"percent":145,"ceiling":3072});
    assert!(open(&game, &bad).is_none());
    let mut seen = false;
    for i in 1..32 {
        let pos = ChunkPos(p.home.0 + i, p.home.1);
        if p.landmarks(pos).is_empty() {
            continue;
        }
        let columns = p.columns(pos);
        let sections = p.sections(pos, &columns);
        seen = columns.as_chunks::<7>().0.iter().enumerate().any(|(i, c)| {
            let (s, l) = Block([
                pos.0 * SIDE + i as i64 / SIDE,
                i64::from(c[0]) + 1,
                pos.1 * SIDE + i as i64 % SIDE,
            ])
            .split();
            c[3] >= 0
                && sections.get(&s.0[1]).and_then(|d| d.get(l)) == Some(p.voxel(c[3] as usize))
        });
        if seen {
            break;
        }
    }
    assert!(seen);
    assert!(p.edit(0., -1.56, false, 0));
    let mut q = open(&game, &recipe).unwrap();
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert_eq!(q.window.journal, p.window.journal);
    for invalid in [
        json!([["shoal:block:missing", 2]]),
        json!([["shoal:block:crust", 0]]),
        json!(vec![("shoal:block:crust", 1); 9]),
    ] {
        let mut bad = recipe.clone();
        bad["biomes"][0]["paint"]["understory"] = invalid;
        assert!(open(&game, &bad).is_none());
    }
    let mut sparse = game.clone();
    let mut counts = Vec::new();
    for density in [0, 25, 100] {
        sparse["landmarks"][0]["cluster"]["density"] = json!(density);
        let play = open(&sparse, &recipe).unwrap();
        counts.push(
            (1..=256)
                .map(|x| play.landmarks(ChunkPos(play.home.0 + x, play.home.1)).len())
                .sum::<usize>(),
        );
    }
    assert_eq!(counts[0], 0);
    assert!(counts[1] > 0 && counts[1] < counts[2]);
    for n in [json!(-1), json!(101), json!(0.2)] {
        sparse["landmarks"][0]["cluster"]["density"] = n;
        assert!(open(&sparse, &recipe).is_none());
    }
    game["landmarks"][0]["cluster"]["biomes"] = json!(["shoal:biome:absent"]);
    assert!(open(&game, &recipe).is_none());
}

#[test]
fn mineral_lenses_reach_real_sections_and_follow_height() {
    let p = Play::new(14, true);
    assert_eq!(p.cloud_height(), Some(1976));
    let mut seen = BTreeSet::new();
    let mut seam = false;
    let g = p.generator;
    let d = p.sampler().unwrap();
    let [x, z] = g.range_plan(0, -3).unwrap().summit;
    assert_eq!(g.column(x, z).height, 2576);
    for mid in [-920, -660, -500, -370, -115, 340, 1760] {
        for i in 0..6 {
            let pos = ChunkPos(x.div_euclid(16) + i, z.div_euclid(16));
            let data = p.sections_at(pos, &p.columns(pos), Some(mid));
            for u in pos.0 * 16..pos.0 * 16 + 16 {
                for v in pos.1 * 16..pos.1 * 16 + 16 {
                    let col = g.column(u, v);
                    for y in mid - 18..=mid + 18 {
                        let at = Block([u, y, v]);
                        let (s, l) = at.split();
                        let Some(voxel) = data.get(&s.0[1]).and_then(|a| a.get(l)) else {
                            continue;
                        };
                        let id = p.materials.entries[voxel.id.index() as usize]
                            .state
                            .id
                            .as_str();
                        if !id.ends_with("_ore") {
                            continue;
                        }
                        assert_eq!(d.substrate(col, at).unwrap().as_str(), id);
                        assert_eq!(d.ground(at, col).material, Some(Material::Ore));
                        assert_eq!(id.contains("deepslate_"), y <= -512);
                        if id.contains("diamond") {
                            assert!(y <= -355)
                        }
                        if id.contains("emerald") {
                            assert!(y >= 100)
                        }
                        seen.insert(
                            id.trim_start_matches("craftverse:block:")
                                .trim_start_matches("deepslate_"),
                        );
                        if u.rem_euclid(16) == 15 {
                            let other = Block([u + 1, y, v]);
                            seam |= d
                                .substrate(g.column(u + 1, v), other)
                                .is_some_and(|b| b.as_str() == id)
                                && g.material(other).is_some();
                        }
                    }
                }
            }
        }
    }
    assert_eq!(seen.len(), 8, "{seen:?}");
    assert!(seam);
}

#[test]
fn valley_cover_and_pale_oaks_reach_real_sections() {
    let p = Play::new(42, true);
    let d = p.sampler().unwrap();
    let surface = |x, z| {
        let col = p.column_data(Some(&d), x, z);
        let y = i64::from(col[1]);
        let pos = Block([x, y, z]).into();
        let sections = p.sections(pos, &p.columns(pos));
        let at = |h| {
            let (s, l) = Block([x, h, z]).split();
            sections
                .get(&s.0[1])
                .and_then(|v| v.get(l))
                .map(|v| p.materials.entries[v.id.index() as usize].state.id.as_str())
        };
        (at(y).unwrap(), at(y + 1))
    };
    // The two former white patches in the confluence view may change biome.
    for (x, z) in [(19800, 4676), (19960, 4421)] {
        let (top, _) = surface(x, z);
        assert!(
            !matches!(
                top,
                "craftverse:block:calcite" | "craftverse:block:snow_block" | "craftverse:block:ice"
            ),
            "{x},{z} {top}"
        );
    }
    let rows: Vec<(StableId, StableId, [i64; 3], String)> =
        serde_json::from_str(include_str!("../../../content/tests/fixtures/atlas.json")).unwrap();
    let witness = |name| {
        let (_, _, xyz, _) = rows
            .iter()
            .find(|(_, id, _, variant)| id.as_str() == name && variant.is_empty())
            .unwrap();
        Block(*xyz)
    };
    let Block([x, _, z]) = witness("craftverse:biome:salt_dunes");
    let (u, v) = (-32..=32)
        .step_by(4)
        .flat_map(|i| (-32..=32).step_by(4).map(move |j| (x + i, z + j)))
        .find(|&(u, v)| {
            d.surface(u, v).unwrap().biome.is_some_and(|b| {
                b.id.as_str() == "craftverse:biome:salt_dunes"
                    && b.paint
                        .as_ref()
                        .unwrap()
                        .steep_top(&p.generator, u, v)
                        .is_none()
            })
        })
        .expect("exposed salt dune");
    assert_eq!(surface(u, v).0, "craftverse:block:sandstone");

    let ChunkPos(cx, cz) = witness("craftverse:biome:ghostwood").into();
    let root = (-6..=6)
        .flat_map(|i| (-6..=6).map(move |j| ChunkPos(cx + i, cz + j)))
        .flat_map(|pos| p.landmarks(pos))
        .find(|part| {
            p.materials.entries[part.material].state.id.as_str() == "craftverse:block:pale_oak_log"
        })
        .expect("pale oak near ghostwood witness");
    let [x, y, z] = root.min;
    let sample = d.surface(x, z).unwrap();
    assert_eq!(
        sample.biome.unwrap().id.as_str(),
        "craftverse:biome:ghostwood"
    );
    assert_eq!(y, sample.at.0[1] + 1);
    let (soil, trunk) = surface(x, z);
    assert_eq!(soil, "craftverse:block:pale_moss_block");
    assert_eq!(trunk, Some("craftverse:block:pale_oak_log"));
}
