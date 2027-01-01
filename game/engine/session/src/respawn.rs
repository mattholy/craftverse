//! Check candidate positions against the generated terrain plus the latest journal,
//! even if the actor died far outside the spawn window.
use super::*;
use craftverse_engine::physics::Shape;

impl Play {
    fn safe_spawn(&self, offset: [i64; 2]) -> Option<Block> {
        self.safe_near(self.spawn_point, offset)
    }
    pub(super) fn safe_near(&self, center: Block, offset: [i64; 2]) -> Option<Block> {
        let [x, y, z] = center.0;
        let mut cache = BTreeMap::new();
        let mut cell = |block: Block| {
            let pos = ChunkPos::from(block);
            let sections = cache
                .entry(pos)
                .or_insert_with(|| self.sections_at(pos, &self.columns(pos), self.deep_at(center)));
            let (section, local) = block.split();
            sections.get(&section.0[1]).and_then(|s| s.get(local))
        };
        let height = i64::from((self.game.actor.height + UNIT - 1) / UNIT);
        for radius in 0i64..=4 {
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    if dx.abs().max(dz.abs()) != radius {
                        continue;
                    }
                    for dy in [0, 1, -1, 2, -2, 3, -3, 4, -4] {
                        let at = |h| Block([x + offset[0] + dx, y + dy + h, z + offset[1] + dz]);
                        if !self.bounds.contains(at(-1)) || !self.bounds.contains(at(height - 1)) {
                            continue;
                        }
                        if cell(at(-1)).is_some_and(|v| {
                            self.shapes.shape(v) == Shape::Full
                                && v.id.index() as usize != self.materials.liquid
                        }) && (0..height).all(|h| cell(at(h)).is_none())
                        {
                            return Some(at(0));
                        }
                    }
                }
            }
        }
        None
    }

    pub(super) fn respawn(&mut self) -> Option<()> {
        (self.dead() && self.mode != modes::Mode::Hardcore).then_some(())?;
        let offset = self.rules.life.as_ref()?.respawn.offset;
        let lost = self.in_void();
        let mut feet = self.actor.body.origin().0.0;
        let spawn = if let Some(at) = self.safe_spawn(offset) {
            at
        } else {
            if self.instance == self.start_id {
                return None;
            }
            let old = self.destination(&self.instance)?;
            self.change_instance(self.destination(&self.start_id)?);
            let Some(at) = self.safe_spawn(offset) else {
                self.change_instance(old);
                return None;
            };
            self.journey.active = Some(self.start_id.clone());
            feet = at.0;
            at
        };
        let body = self.game.actor.body(spawn)?;
        self.items.revive(
            &self.rules,
            if lost { spawn.0 } else { feet },
            (self.instance != self.start_id).then_some(&self.instance),
        )?;
        self.end_trials();
        self.actor.body = body;
        self.actor.eye_height = self.game.actor.eye;
        self.velocity = Velocity::default();
        self.grounded = true;
        self.flying = false;
        self.rebuild();
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    fn shoal(offset: i32) -> Option<Play> {
        macro_rules! source {
            ($path:literal) => {
                include_str!(concat!("../../../../tests/fixtures/packs/shoal/", $path))
            };
        }
        let mut book: Value = serde_json::from_str(source!("data/workshop.json")).unwrap();
        book["starts"][0]["life"]["respawn"]["offset"] = json!([offset, 0]);
        let selection = json!({"root":"shoal","roots":{"shoal":"*"},"packages":[{
            "manifest":source!("manifest.json"),"game":source!("game.json"),"digest":"fixture",
            "files":{
                "data/blocks/brine.json":source!("data/blocks/brine.json"),
        "data/blocks/compactor.json":source!("data/blocks/compactor.json"),
        "data/blocks/duct.json":source!("data/blocks/duct.json"),
        "data/blocks/crate.json":source!("data/blocks/crate.json"),
        "data/blocks/inverse.json":source!("data/blocks/inverse.json"),
        "data/blocks/delay.json":source!("data/blocks/delay.json"),
        "data/blocks/latch.json":source!("data/blocks/latch.json"),
        "data/blocks/beacon.json":source!("data/blocks/beacon.json"),
        "data/blocks/sluice.json":source!("data/blocks/sluice.json"),
        "data/blocks/strand.json":source!("data/blocks/strand.json"),
        "data/blocks/key.json":source!("data/blocks/key.json"),
        "data/blocks/carrots.json":source!("data/blocks/carrots.json"),
                "data/blocks/crust.json":source!("data/blocks/crust.json"),
                "data/blocks/salt_brick.json":source!("data/blocks/salt_brick.json"),
                "data/workshop.json":book.to_string(),
                "data/worldgen.json":source!("data/worldgen.json")
            }
        }]});
        Play::open(42, false, &selection.to_string())
    }
    fn lethal_fall(p: &mut Play) {
        let [x, y, z] = p.spawn_point.0;
        p.actor.body = p.game.actor.body(Block([x, y + 18, z])).unwrap();
        for _ in 0..120 {
            p.step(0., 0., 0., false, false, false);
        }
        assert!(p.dead());
        let before = p.items();
        assert!(!p.step(0., 100., 100., true, false, false));
        assert!(!p.inventory_action(r#"{"quick":["backpack",0]}"#));
        assert!(p.request_edit(0., -0.48, false, "0").is_none());
        assert_eq!(p.items(), before);
    }
    #[test]
    fn retained_shoal_gear_and_milestone_survive_death_once() {
        assert!(shoal(5).is_none());
        let mut p = shoal(2).unwrap();
        p.bind_world("local:save:sea");
        let mine = |p: &mut Play, yaw| {
            for i in 1..=4 {
                p.step(0., 0., 0., false, false, false);
                let event = p.request_edit(yaw, -0.48, false, "0").unwrap();
                assert_eq!(p.commit_edit(&event), if i == 4 { "ok" } else { "working" });
                assert_eq!(p.commit_edit(&event), "stale");
            }
        };
        mine(&mut p, 0.);
        mine(&mut p, 1.57);
        let items = p.items();
        assert!(items.contains("shoal:item:wrap"));
        assert!(p.restore_items(&items));
        assert!(p.items.workshop.life.as_ref().unwrap().claimed);
        assert_eq!(p.items.workshop.life.as_ref().unwrap().xp, 2);
        let expected = p.safe_spawn([2, 0]).unwrap();
        assert_ne!(expected, p.spawn_point);
        lethal_fall(&mut p);
        let save = p.items();
        assert!(p.restore_items(&save));
        assert_eq!(p.command(p.epoch(), r#""respawn""#), "ok");
        assert_eq!(p.actor.body.origin().0, expected);
        assert_eq!(p.items.backpack[0].as_ref().unwrap().durability, Some(6));
        assert!(!p.dead());
        assert_eq!(p.command(p.epoch(), r#""respawn""#), "rejected");
        let state = p.items.workshop.life.as_mut().unwrap();
        assert_eq!(state.xp, 0);
        for _ in 0..2 {
            assert!(state.gain_amount(&p.rules, &mut p.items.backpack, 1))
        }
        assert_eq!(p.items.backpack[2].as_ref().unwrap().count.get(), 1);
    }
    #[test]
    fn unsafe_spawn_falls_back_or_refuses_without_losing_items() {
        let mut p = Play::new(42, false);
        p.bind_world("local:save:land");
        p.items.backpack =
            serde_json::from_str(r#"[{"item":"craftverse:item:dirt","count":2}]"#).unwrap();
        lethal_fall(&mut p);
        let [x, y, z] = p.spawn_point.0;
        let liquid = Some(p.voxel(p.materials.liquid));
        let before = p.items();
        for dx in -4..=4 {
            for dz in -4..=4 {
                for dy in -4..=4 {
                    let b = Block([x + dx, y + dy, z + dz]);
                    p.window
                        .journal
                        .entry(b.into())
                        .or_default()
                        .insert(b, liquid);
                }
            }
        }
        assert!(p.respawn().is_none());
        assert_eq!(p.items(), before);
        p.window.journal.clear();
        p.window
            .journal
            .entry(p.home)
            .or_default()
            .insert(p.spawn_point, liquid);
        p.respawn().unwrap();
        assert_ne!(p.actor.body.origin().0, p.spawn_point);
        assert!(!p.dead());
        assert!(p.items.backpack.iter().all(Option::is_none));
        let view: Value = serde_json::from_str(&p.inventory_view()).unwrap();
        assert_eq!(view["items"]["workshop"]["ground"][0]["stack"]["count"], 2);
        assert!(!p.submerged(0));
        assert!(p.space().overlaps(p.actor.body).unwrap().is_empty());
    }
}

#[test]
fn island_void_death_reloads_and_recovers_stacks_only_once() {
    let mut p = Play::new(42, false);
    p.items.backpack =
        serde_json::from_str(r#"[{"item":"craftverse:item:stone","count":3}]"#).unwrap();
    let sky = r#"{"travel":"craftverse:world:end"}"#;
    assert_eq!(p.command(p.epoch(), sky), "ok");
    let bottom = p.bounds.heights().start;
    p.actor.body = p.game.actor.body(Block([374, bottom + 3, 0])).unwrap();
    p.rebuild();
    for _ in 0..60 {
        p.step(0., 0., 0., false, false, false);
    }
    assert!(p.dead());
    assert_eq!(
        p.command(p.epoch(), r#"{"travel":"craftverse:world:overworld"}"#),
        "rejected"
    );
    let mut q = Play::new(42, false);
    assert!(q.restore_player(&p.player()));
    assert!(q.restore_items(&p.items()));
    assert!(q.respawn().is_some());
    assert!(q.respawn().is_none());
    assert_eq!(q.instance(), "craftverse:world:end");
    assert_eq!(
        q.command(q.epoch(), r#"{"travel":"craftverse:world:nether"}"#),
        "ok"
    );
    assert!(!q.inventory_action(r#"{"pickup":0}"#));
    assert_eq!(q.command(q.epoch(), sky), "ok");
    assert!(q.inventory_action(r#"{"pickup":0}"#));
    assert!(!q.inventory_action(r#"{"pickup":0}"#));
    assert_eq!(q.items.backpack[0].as_ref().unwrap().count.get(), 3);
}
