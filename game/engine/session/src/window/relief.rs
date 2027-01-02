//! Materialise the finite runs supplied by the dimension. Skipping a uniformly
//! filled section avoids thousands of block writes and palette transitions.
use super::*;
use craftverse_engine::coords::Local;

struct Run {
    x: u8,
    z: u8,
    lo: u8,
    hi: u8,
    material: usize,
}

impl Play {
    pub(super) fn relief_sections(
        &self,
        pos: ChunkPos,
        columns: &[i32],
    ) -> BTreeMap<i64, SectionData> {
        let d = self.sampler().expect("playable dimension");
        let mut runs = BTreeMap::<i64, Vec<Run>>::new();
        let mut decor = Vec::new();
        let [min, end] = d.definition().bounds;
        let mut deposits = d.cavern_deposits(pos, min..=end - 1);
        let mut garden = landmarks::cavern::Garden::new(self, &d, pos);
        for (i, col) in columns.as_chunks::<7>().0.iter().enumerate() {
            if col[0] == i32::MIN {
                continue;
            }
            let (u, v) = (i as i64 / SIDE, i as i64 % SIDE);
            let (x, z) = (pos.0 * SIDE + u, pos.1 * SIDE + v);
            let h = i64::from(col[0]);
            let mut plant = col[3] >= 0 && self.bounds.contains(Block([x, h + 1, z]));
            let mut emit = |lo: i64, hi: i64, m| {
                if (lo..=hi).contains(&(h + 1)) {
                    plant = false;
                }
                if col[4] >= 0
                    && (lo..=hi).contains(&(h - 2))
                    && !matches!(m, Material::Bedrock | Material::Lava)
                {
                    decor.push((Block([x, h - 2, z]), col[4] as usize));
                }
                let mut value = self.relief_material(&d, m);
                if hi == h && value != col[2] as usize {
                    if lo == hi {
                        value = col[2] as usize;
                    } else {
                        // A thin paint layer need not consume the whole rock band.
                        decor.push((Block([x, h, z]), col[2] as usize));
                    }
                }
                for sy in lo.div_euclid(SIDE)..=hi.div_euclid(SIDE) {
                    runs.entry(sy).or_default().push(Run {
                        x: u as u8,
                        z: v as u8,
                        lo: (lo - sy * SIDE).max(0) as u8,
                        hi: (hi - sy * SIDE).min(SIDE - 1) as u8,
                        material: value,
                    });
                }
            };
            if self.algorithm == Algorithm::Cavern {
                let column = d.cavern_column(x, z);
                for (lo, hi, m) in column.spans() {
                    emit(lo, hi, m);
                }
                deposits.column(x, z, &column, |y, id| {
                    decor.push((Block([x, y, z]), self.materials.initial[id]));
                });
                if let Some(garden) = &mut garden {
                    garden.scatter(x, z, &column);
                }
            } else {
                d.visit_relief(x, z, emit);
            }
            if plant {
                decor.push((Block([x, h + 1, z]), col[3] as usize));
            }
        }
        let mut sections = BTreeMap::new();
        for (sy, rows) in runs {
            let first = rows[0].material;
            let data = if rows.len() == (SIDE * SIDE) as usize
                && rows
                    .iter()
                    .all(|r| r.lo == 0 && i64::from(r.hi) == SIDE - 1 && r.material == first)
            {
                SectionData::filled(self.voxel(first))
            } else {
                let mut data = SectionData::default();
                for r in rows {
                    let voxel = Some(self.voxel(r.material));
                    for y in r.lo..=r.hi {
                        data.set(Local::new([r.x, y, r.z]).unwrap(), voxel);
                    }
                }
                data
            };
            sections.insert(sy, data);
        }
        if let Some(garden) = garden {
            garden.finish(&mut sections);
        }
        for (b, value) in decor {
            let (s, l) = b.split();
            sections
                .entry(s.0[1])
                .or_default()
                .set(l, Some(self.voxel(value)));
        }
        if let Some(edits) = self.window.journal.get(&pos) {
            for (&b, &value) in edits {
                let (s, l) = b.split();
                sections.entry(s.0[1]).or_default().set(l, value);
            }
        }
        sections
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    pub(super) fn custom(start: &str) -> Value {
        let mut s = ecology::tests::selection();
        let package = &mut s["packages"][0];
        let mut game: Value = serde_json::from_str(package["game"].as_str().unwrap()).unwrap();
        game["spawn"] = json!("land");
        game["travel"]
            .as_array_mut()
            .unwrap()
            .push(json!("shoal:world:abyss"));
        package["game"] = json!(game.to_string());
        let file = &mut package["files"]["data/worldgen.json"];
        let mut recipes: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
        let t = &mut recipes["templates"][0];
        t["start"] = json!(start);
        t.as_object_mut().unwrap().remove("spawn");
        t["instances"].as_array_mut().unwrap().push(json!({
            "id":"shoal:world:abyss","dimension":"shoal:dimension:caves","salt":182
        }));
        recipes["dimensions"][1] = json!({
            "id":"shoal:dimension:sky","algorithm":"Islands","bounds":[-100,192],
            "archipelago":{"center_y":42,"radius":65,"void_radius":155,"spacing":128,"heights":[-50,135]},
            "materials":[["Starstone","shoal:block:crust"]]
        });
        recipes["dimensions"].as_array_mut().unwrap().push(json!({
            "id":"shoal:dimension:caves","algorithm":"Cavern","bounds":[-144,374],"lava_level":-35,
            "vaults":{"scale":122,"tiers":2,"crust":3},
            "materials":[["Bedrock","shoal:block:salt_brick"],["CavernRock","shoal:block:crust"],["Lava","shoal:block:brine"]]
        }));
        recipes["biomes"][0]["targets"]
            .as_array_mut()
            .unwrap()
            .push(json!("shoal:dimension:caves"));
        *file = json!(recipes.to_string());
        s
    }

    fn go(p: &mut Play, id: &str) {
        assert_eq!(
            p.command(p.epoch(), &json!({"travel":id}).to_string()),
            "ok"
        );
    }

    #[test]
    fn official_template_can_mount_an_independent_dimension_and_reopen_it() {
        let root = craftverse_content::official_package("root");
        let mut files: BTreeMap<_, _> = root.files.iter().map(|f| (f.path, f.json)).collect();
        let mut manifest: Value = serde_json::from_str(root.manifest).unwrap();
        manifest["dependencies"] = json!({"aerie":"=0.1.0"});
        let path = "data/worldgen.json";
        let mut recipe: Value = serde_json::from_str(files[path]).unwrap();
        recipe["templates"][0]["imports"] = json!(["aerie:world:reef"]);
        let world = recipe.to_string();
        files.insert(path, &world);
        let mut game: Value =
            serde_json::from_str(include_str!("../../../../content/game.json")).unwrap();
        game["travel"]
            .as_array_mut()
            .unwrap()
            .push(json!("aerie:world:reef"));
        let mut s = json!({"root":"craftverse","roots":{"craftverse":"*"},"packages":[
            {"manifest":manifest.to_string(),"digest":root.digest,"files":files,"game":game.to_string()},
            {"manifest":include_str!("../../../../../tests/fixtures/packs/aerie/manifest.json"),"digest":"addon",
             "files":{"data/worldgen.json":include_str!("../../../../../tests/fixtures/packs/aerie/data/worldgen.json")}}
        ]});
        let selection = s.to_string();
        let open = || Play::open(42, true, &selection).unwrap();
        let mut p = open();
        go(&mut p, "aerie:world:reef");
        assert_eq!(p.spawn_point, Block([0, 32, 0]));
        while p.stream() {}
        assert_eq!(p.bounds.heights(), -96..224);
        let target = p.pick(0., -1.56).unwrap().block;
        assert!(p.edit(0., -1.56, false, 0));
        let mut q = open();
        for key in p.take_regions() {
            assert!(q.restore_region(&key, &p.region(&key).unwrap()));
        }
        assert!(q.restore_player(&p.player()));
        assert_eq!(q.instance(), "aerie:world:reef");
        assert_eq!(q.world.get(target).unwrap(), None);
        go(&mut q, "craftverse:world:overworld");
        assert_eq!(q.bounds.heights(), -1024..3072);
        s["packages"].as_array_mut().unwrap().pop();
        assert!(Play::open(42, true, &s.to_string()).is_none());
    }

    #[test]
    fn independent_root_starts_in_either_profile_edits_and_reloads_in_the_other() {
        for (start, next) in [
            ("shoal:world:clouds", "shoal:world:abyss"),
            ("shoal:world:abyss", "shoal:world:clouds"),
        ] {
            let selection = custom(start).to_string();
            let open = || Play::open(42, true, &selection).unwrap();
            let mut p = open();
            assert_eq!(p.instance(), start);
            assert!(!p.package_lock().contains("craftverse"));
            assert!(!p.recipe().contains("craftverse"));
            let here = p.spawn_point;
            if start == "shoal:world:clouds" {
                assert_eq!(here, Block([0, 43, 0]));
            } else {
                let [x, _, z] = here.0;
                for y in [-144, 373] {
                    let v = p.world.get(Block([x, y, z])).unwrap().unwrap();
                    assert_eq!(
                        p.materials.entries[v.id.index() as usize].state.id.as_str(),
                        "shoal:block:salt_brick"
                    );
                }
            }
            let target = p.pick(0., -1.56).unwrap().block;
            assert!(p.edit(0., -1.56, false, 0));
            go(&mut p, next);
            let mut q = open();
            for key in p.take_regions() {
                assert!(q.restore_region(&key, &p.region(&key).unwrap()));
            }
            assert!(q.restore_player(&p.player()));
            assert_eq!(q.instance(), next);
            assert_eq!(q.eye(), p.eye());
            go(&mut q, start);
            while q.stream() {}
            assert!(q.world.get(target).unwrap().is_none());
            go(&mut q, "shoal:world:inlet");
            assert!(q.is_terrain());
            assert_eq!(q.generator, q.generator.with_foothills(24).unwrap());
        }
    }

    #[test]
    fn standalone_cavern_clips_to_its_own_bounds_and_palette_without_a_horizon() {
        let mut p = Play::open(42, true, &custom("shoal:world:abyss").to_string()).unwrap();
        assert!(p.set_distance(0));
        assert_eq!(
            p.bind_tiles(&["shoal:block:crust".into(), "shoal:block:salt_brick".into()]),
            2
        );
        while p.stream() {}
        let pose = craftverse_engine::mesh::Pose {
            origin: p.eye().try_into().unwrap(),
            yaw: 0.,
            pitch: 0.,
            fov_y: 70f32.to_radians(),
            aspect: 16. / 9.,
            near: 0.04,
            far: 4096.,
        };
        let frame = p.frame(pose, 720);
        assert_eq!(frame.horizon_m, 0.);
        let mut checked = 0;
        for (key, data) in frame.upload {
            match key {
                view::Key::Far(_) => {
                    for y in [-144., 373.] {
                        assert!(data.iter().any(|q| q[1] >= y
                            && q[1] - q[8] < y
                            && (-1. - q[3]) as u32 & 2047 == 2));
                    }
                    checked += 1;
                }
                view::Key::Dynamic => {
                    assert_eq!(
                        data.iter()
                            .filter(|q| q[1] == -144.
                                && q[3] as u32 / 8 == 1
                                && q[7].max(q[8]) == 518.)
                            .count(),
                        4
                    );
                }
                _ => {}
            }
        }
        assert!(checked > 0 && frame.draw.contains(&view::Key::Dynamic));
        go(&mut p, "shoal:world:clouds");
        assert!(p.atmosphere()[3] >= 0.);
    }

    #[test]
    fn standalone_cavern_veins_use_the_active_package_and_reject_invalid_hosts() {
        let vein = json!({
            "salt":812,"block":"shoal:block:salt_brick","hosts":["CavernRock"],"size":7,
            "profile":[[-96,300],[180,120]],"double_in":"Columns","buried":100
        });
        let open = |veins: Value| {
            let mut s = custom("shoal:world:abyss");
            let file = &mut s["packages"][0]["files"]["data/worldgen.json"];
            let mut world: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
            world["dimensions"][2]["veins"] = veins;
            *file = json!(world.to_string());
            Play::open(42, true, &s.to_string())
        };
        let p = open(json!([vein])).unwrap();
        assert!(!p.package_lock().contains("craftverse"));
        let d = p.sampler().unwrap();
        let mut ores = 0;
        let pos = ChunkPos::from(p.spawn_point);
        for (sy, row) in p.world.chunk(pos).unwrap().sections() {
            for (l, v) in row.cells() {
                let at = Section([pos.0, sy, pos.1]).block(l).unwrap();
                if (-96..=-65).contains(&at.0[1])
                    && v == p.voxel(p.materials.initial["shoal:block:salt_brick"])
                {
                    assert_eq!(
                        d.sample(at).unwrap().mineral.unwrap().as_str(),
                        "shoal:block:salt_brick"
                    );
                    ores += 1;
                }
            }
        }
        assert!(ores > 0);
        for (key, value) in [
            ("hosts", json!([])),
            ("hosts", json!(["Bedrock"])),
            ("hosts", json!(["Lava"])),
            ("hosts", json!(["Basalt", "Basalt"])),
            ("size", json!(0)),
            ("size", json!(17)),
            ("radius", json!(2)),
            ("min_surface", json!(0)),
            ("double_in", json!("invalid")),
            ("block", json!("shoal:block:missing")),
            ("block", json!("craftverse:block:nether_gold_ore")),
            ("profile", json!([[-160, 250], [110, 750]])),
        ] {
            let mut bad = vein.clone();
            bad[key] = value;
            assert!(open(json!([bad])).is_none(), "{key}");
        }
        assert!(open(json!([vein, vein])).is_none());
    }

    #[test]
    fn wrong_algorithm_duplicate_or_foreign_bindings_fail_before_play() {
        for (i, k, v) in [
            (0, "vaults", json!({"scale":100,"crust":1,"tiers":1})),
            (1, "bounds", json!([-40000, 40000])),
            (
                1,
                "materials",
                json!([
                    ["Starstone", "shoal:block:crust"],
                    ["Starstone", "shoal:block:crust"]
                ]),
            ),
            (2, "materials", json!([["Bedrock", "dune:block:ripple"]])),
            (
                2,
                "materials",
                json!([["Bedrock", "shoal:block:no_such_block"]]),
            ),
            (
                2,
                "archipelago",
                json!({"center_y":42,"radius":65,"void_radius":155,"spacing":128,"heights":[0,10]}),
            ),
        ] {
            let mut s = custom("shoal:world:clouds");
            let file = &mut s["packages"][0]["files"]["data/worldgen.json"];
            let mut rules: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
            rules["dimensions"][i][k] = v;
            *file = json!(rules.to_string());
            assert!(Play::open(42, true, &s.to_string()).is_none(), "{i} {k}");
        }
    }

    #[test]
    fn live_columns_match_every_elevation_including_seals_void_and_falls() {
        let mut p = Play::new(2027, true);
        let target = p
            .destination(&"craftverse:world:nether".to_owned().try_into().unwrap())
            .unwrap();
        p.change_instance(target);
        let vent = {
            let d = p.sampler().unwrap();
            (-192..192)
                .flat_map(|x| (-192..192).map(move |z| (x, z)))
                .find(|&(x, z)| {
                    d.cavern_column(x, z)
                        .spans()
                        .any(|(lo, hi, m)| m == Material::Lava && hi > 0 && hi - lo > 12)
                })
                .expect("natural lava column")
        };
        for (id, x, z) in [
            ("craftverse:world:nether", vent.0, vent.1),
            ("craftverse:world:nether", -1960, -1912),
            ("craftverse:world:end", 0, 0),
            ("craftverse:world:end", 510, -19),
        ] {
            let target = p.destination(&id.to_owned().try_into().unwrap()).unwrap();
            p.change_instance(target);
            let pos = ChunkPos::from(Block([x, 0, z]));
            let cols = p.columns(pos);
            let live = p.sections(pos, &cols);
            // Point queries describe the substrate. Compare the entire raw
            // column and check that growth preserves every solid and liquid.
            let features = std::mem::take(&mut p.game.cavern_features);
            let data = p.sections(pos, &cols);
            p.game.cavern_features = features;
            let d = p.sampler().unwrap();
            for y in p.bounds.heights() {
                let at = Block([x, y, z]);
                let (s, l) = at.split();
                let sample = d.sample(at).unwrap();
                let expect = p.relief_block(&d, &sample, false).map(|m| p.voxel(m));
                if expect.is_some() || p.algorithm == Algorithm::Islands {
                    assert_eq!(
                        live.get(&s.0[1]).and_then(|row| row.get(l)),
                        expect,
                        "live {id} {at:?}"
                    );
                }
                assert_eq!(
                    data.get(&s.0[1]).and_then(|row| row.get(l)),
                    expect,
                    "{id} {at:?}"
                );
            }
            if p.algorithm == Algorithm::Islands && x != 0 {
                assert!(data.is_empty())
            }
        }
    }
}

#[cfg(test)]
mod cavern_tests;
