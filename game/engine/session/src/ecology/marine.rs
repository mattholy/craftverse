use super::*;
use craftverse_engine::{physics::Shape, terrain::SEA_LEVEL};

impl Play {
    /// Grow through already filled water sections. Cover and player edits have priority.
    pub(crate) fn grow_marine(
        &self,
        sampler: &Dimension<'_>,
        x: i64,
        z: i64,
        set: &mut impl FnMut(Block, Option<Voxel>),
    ) {
        let c = self.generator.column(x, z);
        let (Some(sea), Some(top)) = (c.marine, c.water) else {
            return;
        };
        let Some(paint) = sampler
            .ground(Block([x, c.height, z]), c)
            .biome
            .and_then(|b| b.paint.as_ref())
        else {
            return;
        };
        if let Some((stem, tip, height)) =
            paint.marine_growth(&self.generator, x, z, top - c.height, sea.surface)
        {
            let stem = self.voxel(self.materials.initial[stem]);
            let tip = self.voxel(self.materials.initial[tip]);
            for dy in 1..=height {
                set(
                    Block([x, c.height + dy, z]),
                    Some(if dy == height { tip } else { stem }),
                );
            }
        }
    }
}

impl materials::Materials {
    // A cross model in the natural ocean column shares the surrounding fluid.
    // Keep it selectable but do not create an air pocket or a box of water faces.
    pub(crate) fn waterlogged(&self, g: &Generator, Block([x, y, z]): Block, voxel: Voxel) -> bool {
        if y >= SEA_LEVEL || self.entries[voxel.id.index() as usize].geometry != Shape::Cross {
            return false;
        }
        let column = g.column(x, z);
        column.marine.is_some() && y > column.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn marine_package_clips_growth_under_cover_and_rejects_bad_rules() {
        let mut s = super::super::tests::selection();
        s["roots"] = json!({"shoal":"*"});
        s["packages"].as_array_mut().unwrap().truncate(1);
        let path = "data/worldgen.json";
        let mut recipe: Value =
            serde_json::from_str(s["packages"][0]["files"][path].as_str().unwrap()).unwrap();
        let patch = json!({
            "salt":1,"temperature":[-100,500],"depth":[1,1024],"scale":24,
            "threshold":0,"bed":"shoal:block:salt_brick",
            "growth":{"height":[32,32],"density":100,"species":[["shoal:block:crust","shoal:block:salt_brick"]]}
        });
        recipe["biomes"].as_array_mut().unwrap().push(json!({
            "id":"shoal:biome:banks","targets":["shoal:dimension:shore"],"habitat":"Seafloor","weight":1,
            "priority":2,"paint":{"top":"shoal:block:crust","marine":[patch]}
        }));
        let open = |recipe: &Value| {
            let mut game = s.clone();
            game["packages"][0]["files"][path] = json!(recipe.to_string());
            Play::open(2027, true, &game.to_string())
        };
        let p = open(&recipe).unwrap();
        let d = p.sampler().unwrap();
        let x = (25000..33500)
            .step_by(8)
            .find(|&x| {
                let c = p.generator.column(x, 0);
                c.marine.is_some() && (-30..=-4).contains(&c.height)
            })
            .unwrap();
        let h = p.generator.column(x, 0).height;
        let pos = Block([x, h, 0]).into();
        let sections = p.sections(pos, &p.columns(pos));
        let at = |y| {
            let (s, l) = Block([x, y, 0]).split();
            sections
                .get(&s.0[1])
                .and_then(|s| s.get(l))
                .map(|v| p.materials.entries[v.id.index() as usize].state.id.as_str())
        };
        assert_eq!(at(h), Some("shoal:block:salt_brick"));
        assert_eq!(at(h + 1), Some("shoal:block:crust"));
        assert_eq!(at(-1), Some("shoal:block:salt_brick"));
        assert_eq!(at(0), Some("shoal:block:brine"));
        assert_eq!(at(1), None);
        let paint = d
            .surface(x, 0)
            .unwrap()
            .biome
            .unwrap()
            .paint
            .as_ref()
            .unwrap();
        assert!(paint.marine_growth(&p.generator, x, 0, 1, 150).is_none());
        assert!(paint.marine_growth(&p.generator, x, 0, 10, 501).is_none());
        for (path, bad) in [
            ("bed", json!("shoal:block:missing")),
            ("growth/species/0/1", json!("shoal:block:missing")),
            ("depth", json!([4, 3])),
            ("temperature", json!([24, 23])),
            ("scale", json!(0)),
            ("threshold", json!(101)),
            ("growth/density", json!(101)),
            ("growth/height", json!([1, 33])),
            ("growth/species", json!([])),
        ] {
            let mut bad_recipe = recipe.clone();
            *bad_recipe
                .pointer_mut(&format!("/biomes/1/paint/marine/0/{path}"))
                .unwrap() = bad;
            assert!(open(&bad_recipe).is_none(), "{path}");
        }
        let mut duplicate = recipe.clone();
        duplicate["biomes"][1]["paint"]["marine"] = json!([patch, patch]);
        assert!(open(&duplicate).is_none());
        recipe["biomes"][1]["habitat"] = json!("River");
        assert!(open(&recipe).is_none());
    }
    #[test]
    fn marine_beds_and_waterlogged_shoots_reach_the_playable_world() {
        use craftverse_engine::{
            mesh::MeshCache,
            terrain::{Channel, WaterBody},
        };
        let mut p = Play::new(2027, true);
        let mut flora = BTreeSet::new();
        let mut beds = BTreeSet::new();
        let mut kelp = None;
        for (x, z) in [(29240i64, -3152i64), (29624, -1184)] {
            let d = p.sampler().unwrap();
            for i in 0..=1 {
                let pos = ChunkPos(x / SIDE + i, z.div_euclid(SIDE));
                let sections = p.sections(pos, &p.columns(pos));
                for x in pos.0 * SIDE..(pos.0 + 1) * SIDE {
                    for z in pos.1 * SIDE..(pos.1 + 1) * SIDE {
                        let c = p.generator.column(x, z);
                        let Some(sea) = c.marine else { continue };
                        let paint = d
                            .surface(x, z)
                            .unwrap()
                            .biome
                            .unwrap()
                            .paint
                            .as_ref()
                            .unwrap();
                        let at = |y| {
                            let (s, l) = Block([x, y, z]).split();
                            sections
                                .get(&s.0[1])
                                .and_then(|s| s.get(l))
                                .map(|v| &p.materials.entries[v.id.index() as usize].state.id)
                        };
                        let bed = paint
                            .marine_top(&p.generator, x, z, -c.height, sea.surface)
                            .unwrap_or(&paint.top);
                        assert_eq!(at(c.height), Some(bed));
                        beds.insert(bed.clone());
                        assert_eq!(at(0), Some(&p.game.layers.liquid));
                        assert!(at(1).is_none());
                        if let Some((stem, tip, h)) =
                            paint.marine_growth(&p.generator, x, z, -c.height, sea.surface)
                        {
                            assert!(c.height + h < 0);
                            for dy in 1..h {
                                assert_eq!(at(c.height + dy), Some(stem));
                            }
                            assert_eq!(at(c.height + h), Some(tip));
                            assert_eq!(at(c.height + h + 1), Some(&p.game.layers.liquid));
                            flora.insert(tip.as_str().to_owned());
                            if tip.as_str() == "craftverse:block:kelp" && h >= 3 {
                                kelp = Some(Block([x, c.height + 1, z]));
                            }
                        }
                    }
                }
            }
        }
        assert!(beds.len() >= 2);
        assert!(flora.contains("craftverse:block:seagrass"));
        assert!(flora.iter().any(|id| id.contains("coral")));
        let d = p.sampler().unwrap();
        for (reach, body) in [(0, WaterBody::River), (2000, WaterBody::Lake)] {
            let [x, z] = (-4..=4)
                .flat_map(|i| (-4..=4).map(move |j| (i, j)))
                .filter_map(|(i, j)| {
                    p.generator
                        .range_plan(i, j)?
                        .river_point(Channel::Main, reach)
                })
                .find(|&[x, z]| p.generator.column(x, z).body == Some(body))
                .unwrap();
            p.grow_marine(&d, x, z, &mut |_, _| panic!("marine growth in {body:?}"));
        }
        let foot = kelp.unwrap();
        p.actor.body = p.game.actor.body(foot).unwrap();
        p.rebuild();
        assert!(p.space().overlaps(p.actor.body).unwrap().is_empty());
        assert!(p.submerged(0) && p.submerged(p.actor.eye_height));
        let voxel = p.world.get(foot).unwrap().unwrap();
        assert_eq!(
            p.materials.entries[voxel.id.index() as usize]
                .state
                .id
                .as_str(),
            "craftverse:block:kelp_plant"
        );
        // A water/kelp interface is internal. The sea/air surface must survive.
        let chunk = p.world.chunk(foot.into()).unwrap();
        let mut omitted = 0;
        let mut open = 0;
        let mut mesh = MeshCache::new();
        for (y, data) in chunk.sections() {
            let section = Section([foot.0[0].div_euclid(16), y, foot.0[2].div_euclid(16)]);
            mesh.ensure_world_filtered(section, 0, data, [true; 6], &p.world, |src, at, cell| {
                src.id.index() as usize == p.materials.liquid
                    && p.materials.waterlogged(&p.generator, at, cell)
            });
            for q in mesh.quads(section).unwrap() {
                if q.surface.material.index() as usize != p.materials.liquid {
                    continue;
                }
                let Some(neighbor) = q.face.neighbor(q.block) else {
                    continue;
                };
                if let Ok(Some(v)) = p.world.get(neighbor) {
                    assert!(!p.materials.waterlogged(&p.generator, neighbor, v));
                }
                if neighbor.0[1] == 1 {
                    open += 1;
                }
            }
            for (local, v) in data.cells() {
                if p.materials
                    .waterlogged(&p.generator, section.block(local).unwrap(), v)
                {
                    omitted += 1;
                }
            }
        }
        assert!(omitted > 0 && open > 0);
        let mut q = Play::new(2027, true);
        assert!(q.restore_player(&p.player()));
        assert_eq!(q.world.get(foot).unwrap(), Some(voxel));
        assert!(q.submerged(q.actor.eye_height));
    }
}
