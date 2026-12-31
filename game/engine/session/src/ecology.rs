use super::*;
use craftverse_engine::terrain::dimensions::{Dimension, Paint};
impl Play {
    pub(super) fn sampler(&self) -> Option<Dimension<'_>> {
        if !self.painted {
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
    pub(super) fn column_data(&self, d: Option<&Dimension<'_>>, x: i64, z: i64) -> [i32; 5] {
        let c = self.generator.column(x, z);
        let paint = d
            .and_then(|d| d.ground(Block([x, c.height, z]), c).biome)
            .and_then(|b| b.paint.as_ref());
        let top = paint.map_or_else(
            || self.surface(c.surface),
            |p| self.materials.initial[&p.top],
        );
        let mut data = [
            c.height as i32,
            c.water.unwrap_or(c.height) as i32,
            top as i32,
            -1,
            -1,
        ];
        if let Some(Paint { plant, ore, .. }) = paint {
            for (slot, rule) in [(3, plant), (4, ore)] {
                if let Some((id, n)) = rule
                    && self
                        .generator
                        .draw(930 + slot as u64, x, z)
                        .is_multiple_of(u64::from(n.get()))
                    && (slot != 3
                        || (c.water.is_none()
                            && ChunkPos::from(Block([x, c.height, z])) != self.home))
                {
                    data[slot] = self.materials.initial[id] as i32;
                }
            }
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    fn selection() -> Value {
        macro_rules! src {
            ($path:literal) => {
                include_str!(concat!("../../../../mod_sdk/examples/", $path))
            };
        }
        json!({"root":"shoal","roots":{"shoal":"*","dune":"*"},"packages":[
        {"manifest":src!("shoal/manifest.json"),"digest":"shoal","game":src!("shoal/game.json"),"files":{
        "data/workshop.json":src!("shoal/data/workshop.json"),"data/worldgen.json":src!("shoal/data/worldgen.json"),
        "data/blocks/crust.json":src!("shoal/data/blocks/crust.json"),"data/blocks/brine.json":src!("shoal/data/blocks/brine.json"),"data/blocks/salt_brick.json":src!("shoal/data/blocks/salt_brick.json")
        }},
        {"manifest":src!("dune/manifest.json"),"digest":"dune","files":{"data/worldgen.json":src!("dune/data/worldgen.json"),"data/blocks/ripple.json":src!("dune/data/blocks/ripple.json")}}
        ]})
    }
    #[test]
    fn data_only_ground_changes_real_cells_and_rejects_invalid_bindings() {
        let mut s = selection();
        let open = |s: &Value| Play::open(42, true, false, &s.to_string());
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
                "dune:ripple"
            );
            assert!(a.bind_world("local:shore"));
            let e = a
                .request_edit(0., -0.48, false, "shoal:salt_brick")
                .unwrap();
            assert_eq!(a.commit_edit(&e), "ok");
            assert_eq!(a.world.get(at).unwrap(), None);
        }
        let path = "data/worldgen.json";
        let old: Value =
            serde_json::from_str(s["packages"][0]["files"][path].as_str().unwrap()).unwrap();
        for (pointer, value) in [
            ("/biomes/0/paint/top", json!("dune:missing")),
            ("/biomes/0/paint/ore/1", json!(0)),
            ("/biomes/0/paint/structure", json!("dune:no")),
            ("/structures/0/parts/0/1/1", json!(70)),
            ("/structures/0/parts/0/2", json!("dune:missing")),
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
        ("dunes", -12000, -8440, ["sand", "cedar", "rock"]),
        ("grassland", -12000, -1053, ["grass", "leaves", "rock"]),
        ("woodland", -12000, 8381, ["soil", "cedar", "slate"]),
        ("snowplain", -8150, 549, ["snow", "leaves", "brick"]),
    ] {
        let wanted = format!("craftverse:{name}");
        assert_eq!(d.surface(x, z).unwrap().biome.unwrap().id.as_str(), wanted);
        let mut seen = [false; 3];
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
                        for (k, h) in [0, 1, -2].into_iter().enumerate() {
                            let (sect, local) = Block([x, s.at.0[1] + h, z]).split();
                            if let Some(v) = sections.get(&sect.0[1]).and_then(|s| s.get(local)) {
                                seen[k] |=
                                    p.materials.entries[v.id.index() as usize].state.id.as_str()
                                        == format!("craftverse:{}", expected[k]);
                            }
                        }
                        if seen == [true; 3] {
                            break 'area;
                        }
                    }
                }
            }
        }
        assert_eq!(seen, [true; 3], "{name}");
    }
}
