//! Material bindings and active movement for the shared 60 Hz host.
use super::*;
use craftverse_engine::{
    physics::{Forces, Shape},
    registry::{BlockDefinition, Medium},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Physics {
    gravity: f64,
    air_drag: f64,
    passable_drag: f64,
    jump_speed: f64,
    swim_force: f64,
}
impl Default for Physics {
    fn default() -> Self {
        Self {
            gravity: 9.8,
            air_drag: 0.008,
            passable_drag: 0.3,
            jump_speed: 5.25,
            swim_force: 20.,
        }
    }
}
impl Physics {
    pub fn valid(&self) -> bool {
        (1.0..=32.).contains(&self.gravity)
            && (0.001..=10.).contains(&self.air_drag)
            && (0.001..=10.).contains(&self.passable_drag)
            && (1.0..=12.).contains(&self.jump_speed)
            && (1.0..=60.).contains(&self.swim_force)
    }
    pub fn air(&self) -> Environment {
        Environment {
            drag: self.air_drag,
            liquid: None,
            movement: 1.,
            freeze: None,
        }
    }
    pub fn bind(
        &self,
        def: &BlockDefinition,
        liquid: bool,
        freeze: Option<craftverse_engine::workshop::Freezing>,
    ) -> Environment {
        let liquid = def.medium.or_else(|| {
            liquid.then_some(Medium {
                drag_milli: 2000,
                living: 970,
                object: 1200,
            })
        });
        let drag = if let Some(cold) = freeze {
            f64::from(cold.drag_milli) / 1000.
        } else if let Some(m) = liquid {
            f64::from(m.drag_milli) / 1000.
        } else if def.collision == Shape::Empty && def.move_percent.is_none() {
            self.passable_drag
        } else {
            self.air_drag
        };
        Environment {
            drag,
            liquid,
            freeze,
            movement: f64::from(def.move_percent.unwrap_or(100)) / 100.,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Environment {
    pub freeze: Option<craftverse_engine::workshop::Freezing>,
    drag: f64,
    pub liquid: Option<Medium>,
    pub movement: f64,
}
impl Environment {
    pub fn forces(self, physics: &Physics, living: bool) -> Forces {
        let buoyancy = self.liquid.map_or(0., |m| {
            f64::from(if living { m.living } else { m.object }) / 1000.
        });
        Forces {
            gravity: physics.gravity,
            drag: self.drag,
            buoyancy,
        }
    }
}

impl materials::Materials {
    pub fn environment(
        &self,
        world: &World,
        terrain: Option<&Generator>,
        at: Block,
        physics: &Physics,
    ) -> Environment {
        let Some(v) = world.get(at).ok().flatten() else {
            return physics.air();
        };
        let mut medium = self.entries[v.id.index() as usize].environment;
        if medium.liquid.is_none() && terrain.is_some_and(|g| self.waterlogged(g, at, v)) {
            let water = self.entries[self.liquid].environment;
            medium.liquid = water.liquid;
            medium.drag = water.drag;
        }
        medium
    }
}

impl Play {
    pub(super) fn environment(&self, at: Block) -> Environment {
        self.materials.environment(
            &self.world,
            self.is_terrain().then_some(&self.generator),
            at,
            &self.game.physics,
        )
    }
    pub(super) fn at_height(&self, height: i32) -> Environment {
        self.environment(self.body_center_at(height))
    }
    pub(super) fn body_center_at(&self, height: i32) -> Block {
        let (block, off) = self.actor.body.origin();
        Block(std::array::from_fn(|i| {
            block.0[i]
                + i64::from((off[i] + if i == 1 { height } else { self.game.actor.half }) / UNIT)
        }))
    }
    pub(super) fn player_velocity(
        &self,
        medium: Environment,
        heading: [f32; 2],
        input: u8,
        posture: Posture,
    ) -> Velocity {
        let [x, z] = heading.map(f64::from);
        let rise = input & RISE != 0;
        let up = f64::from(i32::from(rise) - i32::from(input & LOWER != 0));
        let units = 60. / f64::from(UNIT);
        let effort = if self.exhausted() { 0.5 } else { 1. };
        if self.flying {
            return Velocity::from_speed([
                x * 210. * effort * units,
                up * 160. * units,
                z * 210. * effort * units,
            ]);
        }
        let physics = &self.game.physics;
        let forces = medium.forces(physics, true);
        if medium.liquid.is_some() {
            let force = physics.swim_force * medium.movement;
            return self
                .velocity
                .advance(forces, [x * force * effort, up * force, z * force * effort]);
        }
        let gait = if posture == Posture::Crawl {
            self.game.actor.crawl_speed()
        } else if posture == Posture::Crouch {
            self.game.actor.crouch_speed()
        } else if input & SPRINT != 0 && !self.exhausted() {
            self.game.actor.sprint_speed.unwrap_or(110)
        } else {
            78
        };
        let speed = f64::from(gait) * units * effort * medium.movement;
        let mut v = self.velocity.speed();
        if rise && self.grounded && posture != Posture::Crawl {
            v[1] = physics.jump_speed;
        }
        let traction = if self.grounded {
            let mut floor = self.body_center_at(0);
            floor.0[1] -= 1;
            self.block_name(floor.0)
                .and_then(|id| self.rules.catalog.reaction(id))
                .and_then(|r| r.traction)
                .map_or(1., |n| f64::from(n) / 1000.)
        } else {
            1.
        };
        // Default ground traction sets the desired gait immediately. Mid-air steering
        // has a limited impulse and can't cancel arbitrary momentum in one tick.
        for (axis, target) in [(0, x * speed), (2, z * speed)] {
            v[axis] = if self.grounded {
                v[axis] + (target - v[axis]) * traction
            } else {
                v[axis] + (target - v[axis]).clamp(-0.45, 0.45)
            };
        }
        self.velocity.with_speed(v).advance(forces, [0.; 3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn column(p: &mut Play, material: &str) {
        let [x, y, z] = p.spawn_point.0;
        let voxel = p.voxel(p.materials.initial[material]);
        let commit = p
            .world
            .edit((4..=16).map(|h| (Block([x, y + h, z]), Some(voxel))))
            .unwrap();
        p.record_commit(commit);
        p.actor.body = p.game.actor.body(Block([x, y + 10, z])).unwrap();
        p.grounded = false;
        p.velocity = Velocity::default();
    }
    fn swim(p: &mut Play, flags: u8, ticks: usize) -> f32 {
        let y = p.eye()[1];
        for _ in 0..ticks {
            p.step_input(0., 0., 0., flags);
        }
        p.eye()[1] - y
    }

    #[test]
    fn terminal_speeds_entry_and_swim_controls() {
        let mut p = Play::new(42, true);
        for (name, living, terminal) in [
            (None, true, -35.),
            (Some("craftverse:block:short_grass"), false, -5.715),
            (Some("craftverse:block:sweet_berry_bush"), false, -35.),
            (Some("craftverse:block:water"), true, -0.383),
            (Some("craftverse:block:water"), false, 0.99),
            (Some("craftverse:block:lava"), true, 0.242),
            (Some("craftverse:block:lava"), false, 0.242),
        ] {
            let medium = name.map_or_else(
                || p.game.physics.air(),
                |id| p.materials.entries[p.materials.initial[id]].environment,
            );
            let forces = medium.forces(&p.game.physics, living);
            let mut v = Velocity::default();
            for _ in 0..1500 {
                v = v.advance(forces, [0.; 3]);
            }
            let speed = v.speed()[1];
            println!("{name:?} living={living} terminal={speed:.4}");
            assert!((speed - terminal).abs() < 0.005);
        }
        column(&mut p, "craftverse:block:water");
        assert!((-1.4..-0.9).contains(&swim(&mut p, 0, 240)));
        assert!((swim(&mut p, 0, 60) + 0.383).abs() < 0.003);
        assert!(swim(&mut p, RISE, 60) > 2.);
        assert!(swim(&mut p, LOWER, 60) < -1.);
        column(&mut p, "craftverse:block:lava");
        assert!((0.65..1.05).contains(&swim(&mut p, 0, 240)));
        assert!(swim(&mut p, LOWER, 60) < -1.);
        p.velocity = Velocity::from_speed([0., -35., 0.]);
        assert!(swim(&mut p, 0, 1) < 0.);
        assert!(p.velocity.speed()[1] > -20.);
        swim(&mut p, 0, 180);
        assert!(p.velocity.speed()[1] > 0.);
    }

    #[test]
    fn berry_contact_only_reduces_controlled_movement() {
        let mut p = Play::new(42, true);
        let mut run = |block: Option<&str>| {
            let at = p.spawn_point;
            p.actor.body = p.game.actor.body(at).unwrap();
            p.world
                .set(at, block.map(|id| p.voxel(p.materials.initial[id])))
                .unwrap();
            let x = p.eye()[0];
            p.step_input(0., 0., 100., 0);
            (p.eye()[0] - x) * UNIT as f32
        };
        let air = run(None);
        let grass = run(Some("craftverse:block:short_grass"));
        let bush = run(Some("craftverse:block:sweet_berry_bush"));
        assert!(air > grass && grass > bush && (bush / air - 0.4).abs() < 0.01);
    }

    #[test]
    fn addon_and_standalone_medium_reopen_mid_swim_and_reject_invalid_data() {
        let pack = craftverse_content::official_package("official");
        let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
        let addon = json!({"root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[
            {"manifest":include_str!("../../../../tests/fixtures/packs/bay/manifest.json"),"digest":"bay","files":{}},
            {"manifest":pack.manifest,"digest":pack.digest,"files":files,"game":include_str!("../../../content/game.json")}
        ]});
        let mut solo = ecology::tests::selection();
        solo["roots"] = json!({"shoal":"*"});
        solo["packages"].as_array_mut().unwrap().truncate(1);
        for (mut s, id) in [(addon, "bay:block:foam"), (solo, "shoal:block:foam")] {
            let mut block = json!({"id":id,"name":"Foam","definition":{
                "model":"cube","color":[10,120,200],"queue":"translucent","collision":"empty",
                "initial":{},"states":[{"properties":{},"brightness":0}],
                "medium":{"dragMilli":4000,"living":1100,"object":1010}
            }});
            let mut open = |b: &Value| {
                s["packages"][0]["files"]["data/blocks/foam.json"] = json!(b.to_string());
                Play::open(42, true, &s.to_string())
            };
            let mut p = open(&block).unwrap();
            column(&mut p, id);
            assert!(swim(&mut p, 0, 90) > 0.35);
            let mut q = flow::tests::reload(&mut p, open(&block).unwrap());
            assert_eq!(p.player(), q.player());
            assert_eq!(swim(&mut p, LOWER, 40), swim(&mut q, LOWER, 40));
            assert_eq!(p.player(), q.player());
            for (field, bad) in [
                ("living", json!(2001)),
                ("dragMilli", json!(0)),
                ("object", json!(-1)),
                ("extra", json!(0)),
            ] {
                let mut invalid = block.clone();
                invalid["definition"]["medium"][field] = bad;
                assert!(open(&invalid).is_none());
            }
            block["definition"]["collision"] = json!("full");
            assert!(open(&block).is_none());
        }
    }
}
