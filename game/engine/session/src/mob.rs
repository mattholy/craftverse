use super::*;
use craftverse_engine::inventory::Stack;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "lowercase")]
enum Mind {
    Flee,
    Chase,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Kind {
    pub care: Option<Care>,
    pub trial: Option<Trial>,
    attack: u16,
    mind: Mind,
    sense: u64,
    stride: u64,
    pub id: StableId,
    pub ground: StableId,
    light: [u8; 2],
    cap: usize,
    hp: u16,
    pub color: u32,
    pub drop: Stack,
    #[serde(rename = "extraDrop")]
    pub extra_drop: Option<Stack>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Mob {
    pub kind: StableId,
    pub(super) owner: Option<String>,
    ready: u64,
    stock: u8,
    serial: u64,
    pub at: [i64; 3],
    motion: Locomotion,
    pub(super) hp: u16,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Locomotion {
    #[serde(default, skip_serializing_if = "life::Cold::clear")]
    cold: life::Cold,
    // Horizontal offsets from the cell center, vertical from the floor.
    offset: [i32; 3],
    velocity: Velocity,
    target: Option<[i64; 2]>,
}

impl Mob {
    fn valid_motion(&self) -> bool {
        let [x, y, z] = self.motion.offset;
        let half = UNIT / 2;
        (-half..half).contains(&x)
            && (-half..half).contains(&z)
            && (0..UNIT).contains(&y)
            && self.motion.cold.valid()
            && self.motion.velocity.valid()
            && self
                .motion
                .target
                .is_none_or(|[a, b]| a.abs_diff(self.at[0]) <= 1 && b.abs_diff(self.at[2]) <= 1)
    }
    pub(super) fn position(&self) -> [f64; 3] {
        std::array::from_fn(|i| {
            self.at[i] as f64 + f64::from(self.motion.offset[i]) / f64::from(UNIT)
        })
    }
    pub(super) fn body(&self) -> Aabb {
        let [x, y, z] = self.motion.offset;
        Aabb::new(Block(self.at), [160 + x, y, 160 + z], [704, 960, 704]).unwrap()
    }
    fn advance(
        &mut self,
        space: &Space<'_>,
        physics: &dynamics::Physics,
        medium: dynamics::Environment,
    ) -> bool {
        let [x, _, z] = self.at;
        let [dx, _, dz] = self.motion.offset;
        let mut v = [0., self.motion.velocity.speed()[1], 0.];
        if let Some([a, b]) = self.motion.target {
            let speed = 5. * medium.movement;
            for (i, distance) in [
                (0, (a - x) as i32 * UNIT - dx),
                (2, (b - z) as i32 * UNIT - dz),
            ] {
                v[i] = (f64::from(distance) * 60. / f64::from(UNIT)).clamp(-speed, speed);
            }
        }
        let velocity = self
            .motion
            .velocity
            .with_speed(v)
            .advance(medium.forces(physics, true), [0.; 3]);
        let delta = velocity.delta();
        let Ok(next) = space.move_body(self.body(), delta, UNIT) else {
            return false;
        };
        let (cell, off) = next.body.origin();
        self.at = cell.0;
        self.motion.offset = off;
        for i in [0, 2] {
            let center = off[i] + 352;
            self.at[i] += i64::from(center / UNIT);
            self.motion.offset[i] = center % UNIT - UNIT / 2;
        }
        self.motion.velocity = velocity.after_motion(next.moved, next.grounded);
        if (delta[0] == 0 && delta[2] == 0)
            || next.moved[0] != delta[0]
            || next.moved[2] != delta[2]
            || (self.motion.offset[0] == 0
                && self.motion.offset[2] == 0
                && self.motion.target == Some([self.at[0], self.at[2]]))
        {
            self.motion.target = None;
        }
        next.grounded
    }
}

pub(super) fn register(game: &Game, r: &items::Rules) -> bool {
    let mut ids = BTreeSet::new();
    if game
        .fauna
        .iter()
        .flatten()
        .filter(|k| k.trial.is_some())
        .count()
        > 1
    {
        return false;
    }
    game.combat.as_ref().is_none_or(|c| {
        game.fauna.is_some()
            && c.melee > 0
            && c.shot > 0
            && c.cooldown > 0
            && r.catalog.valid(&c.ammo)
    }) && game.fauna.as_ref().is_none_or(|kinds| {
        game.climate.is_some()
            && kinds.len() <= 8
            && kinds.iter().all(|k| {
                k.id.kind() == "entity"
                    && ids.insert(&k.id)
                    && k.trial.as_ref().is_none_or(|v| {
                        game.combat.is_some()
                            && k.care.is_none()
                            && k.cap == 1
                            && matches!(k.mind, Mind::Chase)
                            && r.catalog.valid(&v.cost)
                            && (1..k.hp).contains(&v.threshold)
                            && v.rage > 0
                            && v.tint <= 0xffffff
                    })
                    && (1..=16).contains(&k.sense)
                    && (12..=240).contains(&k.stride)
                    && k.light[0] <= k.light[1]
                    && k.light[1] <= 100
                    && (1..=8).contains(&k.cap)
                    && k.hp > 0
                    && k.color <= 0xffffff
                    && r.catalog.valid(&k.drop)
                    && k.extra_drop.as_ref().is_none_or(|d| r.catalog.valid(d))
                    && k.care.as_ref().is_none_or(|c| {
                        c.wait > 0
                            && c.stock > 0
                            && [&c.food, &c.price, &c.goods]
                                .into_iter()
                                .all(|s| r.catalog.valid(s))
                    })
            })
    })
}
impl Play {
    pub(super) fn kind(&self, id: &StableId) -> &Kind {
        self.game
            .fauna
            .iter()
            .flatten()
            .find(|k| &k.id == id)
            .unwrap()
    }
    pub(super) fn valid_mobs(&self, id: &StableId, t: &climate::Cycle) -> bool {
        let mut seen = BTreeSet::new();
        (!t.won
            || self
                .game
                .fauna
                .iter()
                .flatten()
                .any(|k| k.trial.is_some() && !t.mobs.iter().any(|m| m.kind == k.id)))
            && t.shot.as_ref().is_none_or(|s| {
                self.game.combat.is_some()
                    && self.valid_at(id, s.pos.map(|v| v.div_euclid(1024)))
                    && (1..=64).contains(&s.life)
                    && s.velocity.valid()
            })
            && t.mobs.len() <= 64
            && t.mobs.iter().all(|m| {
                self.valid_at(id, m.at)
                    && m.valid_motion()
                    && seen.insert(m.serial)
                    && (1..=t.serial).contains(&m.serial)
                    && self.game.fauna.iter().flatten().any(|k| {
                        k.id == m.kind
                            && m.owner
                                .as_ref()
                                .is_none_or(|s| valid_actor(s) && k.care.is_some())
                            && m.stock <= k.care.as_ref().map_or(0, |c| c.stock)
                            && (1..=k.hp).contains(&m.hp)
                            && t.mobs.iter().filter(|v| v.kind == k.id).count() <= k.cap
                    })
            })
    }
    pub(super) fn move_mobs(&mut self) {
        let terrain = self.is_terrain().then_some(&self.generator);
        let space = Space {
            world: &self.world,
            shapes: &self.shapes,
        };
        let mut damage = Vec::new();
        let mut contacts = Vec::new();
        for (index, m) in self
            .sim
            .cycles
            .get_mut(&self.instance)
            .unwrap()
            .mobs
            .iter_mut()
            .enumerate()
        {
            if self.loaded.contains(&Block(m.at).into()) {
                let medium = self.materials.environment(
                    &self.world,
                    terrain,
                    Block(m.at),
                    &self.game.physics,
                );
                if m.advance(&space, &self.game.physics, medium) {
                    contacts.push((m.at, m.motion.offset[1]));
                }
                let cold = self
                    .materials
                    .environment(&self.world, terrain, Block(m.at), &self.game.physics)
                    .freeze;
                let amount = m.motion.cold.advance(cold);
                if amount > 0 {
                    damage.push((index, amount));
                }
            }
        }
        for (feet, offset) in contacts {
            self.press_surface(feet, offset);
        }
        // Retiring an entity must not shift another pending damage target.
        for (index, amount) in damage.into_iter().rev() {
            self.damage_mob(index, amount);
        }
    }
    pub(super) fn think(&mut self) {
        use craftverse_engine::navigation::{Navigator, Step};
        let t = &self.sim.cycles[&self.instance];
        let player = self.actor.body.origin().0.0;
        let mut occupied: BTreeSet<_> = t.mobs.iter().map(|m| m.at).collect();
        for m in &t.mobs {
            if let Some([a, b]) = m.motion.target {
                occupied.insert([a, m.at[1], b]);
            }
        }
        let mut harm = 0_u16;
        let mut moves = vec![];
        for (index, m) in t.mobs.iter().enumerate() {
            let k = self.kind(&m.kind);
            if m.owner.is_some()
                || m.motion.target.is_some()
                || !t.tick.is_multiple_of(k.stride)
                || !self.loaded.contains(&Block(m.at).into())
            {
                continue;
            }
            let diff: [i64; 3] = std::array::from_fn(|i| m.at[i] - player[i]);
            let distance = diff.map(i64::unsigned_abs).into_iter().sum::<u64>();
            if distance > k.sense || distance == 0 {
                continue;
            }
            let goal = match k.mind {
                Mind::Chase if distance > 1 => player,
                Mind::Chase => {
                    harm = harm.saturating_add(k.phase(m).map_or(k.attack, |v| v.rage));
                    continue;
                }
                Mind::Flee => {
                    let mut goal = m.at;
                    let axis = if diff[0].abs() >= diff[2].abs() { 0 } else { 2 };
                    goal[axis] += if diff[axis] >= 0 { 1 } else { -1 };
                    goal
                }
            };
            let body = m.body();
            if let Ok(plan) = Navigator::new(Block(goal), UNIT).next(&self.space(), body, 48)
                && let Step::Move(next) = plan.step
            {
                let dest = next.origin().0.0;
                if dest != player && occupied.insert(dest) {
                    moves.push((index, dest));
                }
            }
        }
        self.hurt(harm);
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        for (i, dest) in moves {
            t.mobs[i].motion.target = Some([dest[0], dest[2]]);
        }
    }
    pub(super) fn populate(&mut self) {
        let Some(kinds) = &self.game.fauna else {
            return;
        };
        let t = &self.sim.cycles[&self.instance];
        if !t.tick.is_multiple_of(120) || t.serial == u64::MAX {
            return;
        }
        let light = (self.atmosphere()[0] * 100.) as u8;
        let Some(k) = kinds.iter().find(|k| {
            k.trial.is_none()
                && (k.light[0]..=k.light[1]).contains(&light)
                && t.mobs.iter().filter(|v| v.kind == k.id).count() < k.cap
        }) else {
            return;
        };
        let [x, y, z] = self.actor.body.origin().0.0;
        let ring = [
            [4, 0],
            [0, -5],
            [-5, 1],
            [1, 6],
            [4, -4],
            [-4, -4],
            [-4, 4],
            [4, 4],
        ];
        for n in 0..8 {
            let [dx, dz] = ring[(n + (t.tick / 120) as usize) % 8];
            for h in (-4..=4).rev() {
                let a = [x + dx, y + h, z + dz];
                if self.block_name([a[0], a[1] - 1, a[2]]) == Some(&k.ground)
                    && self.world.get(Block(a)) == Ok(None)
                    && !t.mobs.iter().any(|v| v.at == a)
                {
                    let t = self.sim.cycles.get_mut(&self.instance).unwrap();
                    t.serial += 1;
                    t.mobs.push(Mob {
                        motion: Locomotion::default(),
                        kind: k.id.clone(),
                        serial: t.serial,
                        owner: None,
                        ready: 0,
                        stock: k.care.as_ref().map_or(0, |c| c.stock),
                        at: a,
                        hp: k.hp,
                    });
                    return;
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use flow::tests::*;
    #[test]
    fn sensing_and_bounded_path() {
        let mut s = ecology::tests::selection();
        let game = &mut s["packages"][0]["game"];
        *game = game.as_str().unwrap().replace("flee", "bogus").into();
        assert!(Play::open(42, true, &s.to_string()).is_none());
        let mut p = other();
        while p.stream() {}
        let [x, y, z] = p.actor.body.origin().0.0;
        let g = p.materials.initial[&p.game.layers.top];
        for i in 0..=6 {
            put(&mut p, [x + i, y - 1, z], Some(g));
            put(&mut p, [x + i, y, z], None);
        }
        let k = &mut p.game.fauna.as_mut().unwrap()[0];
        let t = p.sim.cycles.entry(p.instance.clone()).or_default();
        t.mobs.push(Mob {
            motion: Locomotion::default(),
            at: [x + 2, y, z],
            serial: 1,
            owner: None,
            ready: 0,
            stock: 0,
            kind: k.id.clone(),
            hp: k.hp,
        });
        p.think();
        for _ in 0..14 {
            p.move_mobs();
        }
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].at[0], x + 3);
        p.think();
        for _ in 0..14 {
            p.move_mobs();
        }
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].at[0], x + 3);
        let k = &mut p.game.fauna.as_mut().unwrap()[0];
        k.mind = Mind::Chase;
        k.sense = 6;
        p.think();
        for _ in 0..14 {
            p.move_mobs();
        }
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].at[0], x + 2);
    }
    #[test]
    fn registration_light_sleep_and_identity() {
        for make in [other as fn() -> Play, || Play::new(42, true)] {
            let mut p = make();
            while p.stream() {}
            let k = &p.game.fauna.as_ref().unwrap()[0];
            let g = p.materials.initial[&k.ground];
            let [x, y, z] = p.actor.body.origin().0.0;
            put(&mut p, [x, y - 1, z - 5], Some(g));
            put(&mut p, [x, y, z - 5], None);
            p.game.fauna.as_mut().unwrap().truncate(1);
            p.game.fauna.as_mut().unwrap()[0].cap = 1;
            p.game.fauna.as_mut().unwrap()[0].light = [0, 0];
            tick(&mut p, 120);
            assert!(p.sim.cycles[&p.instance].mobs.is_empty());
            p.game.fauna.as_mut().unwrap()[0].light = [0, 100];
            tick(&mut p, 960);
            let t = &p.sim.cycles[&p.instance];
            assert_eq!(t.mobs.len(), 1);
            let m = &t.mobs[0];
            let name = m.kind.clone();
            let bytes = p.region("simulation").unwrap();
            assert!(
                p.decode_sim(&bytes.replace(name.as_str(), "lost:entity:absent"))
                    .is_none()
            );
            let mut q = reload(&mut p, make());
            q.loaded.clear();
            tick(&mut q, 240);
            let t = &q.sim.cycles[&q.instance];
            assert_eq!(t.mobs[0].kind, name);
            assert_eq!(t.mobs[0].serial, 1);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Care {
    pub food: Stack,
    pub price: Stack,
    pub goods: Stack,
    stock: u8,
    wait: u16,
}
pub(super) fn valid_actor(s: &str) -> bool {
    s.starts_with("player/") && (8..=256).contains(&s.len()) && s.is_ascii()
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Verb {
    Tame,
    Breed,
    Trade,
    Trial,
    Insert,
    Extract,
    Strike,
    Shoot,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Aim {
    verb: Verb,
    yaw: f32,
    pitch: f32,
    slot: usize,
}
impl Play {
    fn aimed(&self, a: &Aim) -> Option<usize> {
        let d = direction(a.yaw, a.pitch);
        let eye = self.eye();
        let reach = self
            .pick(a.yaw, a.pitch)
            .map_or(self.game.actor.reach, |h| h.distance);
        self.sim
            .cycles
            .get(&self.instance)?
            .mobs
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                if !self.loaded.contains(&Block(m.at).into()) {
                    return None;
                }
                let delta: [f64; 3] =
                    std::array::from_fn(|j| m.position()[j] + 0.5 - f64::from(eye[j]));
                let along = delta.iter().zip(d).map(|(x, v)| x * v).sum::<f64>();
                let off = delta.iter().map(|x| x * x).sum::<f64>() - along * along;
                (along > 0.
                    && along < reach
                    && (!matches!(a.verb, Verb::Strike) || along <= 3.)
                    && off < 0.32)
                    .then_some((i, along))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|v| v.0)
    }
    fn perform_cost(
        &self,
        slot: usize,
        cost: &Stack,
        give: Option<&Stack>,
    ) -> Option<Vec<craftverse_engine::inventory::Slot>> {
        use craftverse_engine::inventory::{deposit, take};
        let mut bag = self.items.backpack.clone();
        if take(bag.get_mut(slot)?, cost.count.get())? != *cost {
            return None;
        }
        if let Some(result) = give {
            bag.resize(self.rules.capacity, None);
            let mut reward = Some(result.clone());
            let limit = self.rules.catalog.limit(&reward);
            deposit(&mut reward, &mut bag, limit);
            if reward.is_some() {
                return None;
            }
        }
        Some(bag)
    }
    pub(super) fn perform(&mut self, a: Aim) -> Option<()> {
        if a.slot >= 9 || !a.yaw.is_finite() || !a.pitch.is_finite() {
            return None;
        }
        if matches!(a.verb, Verb::Insert | Verb::Extract) {
            return self.exchange(a.yaw, a.pitch, a.slot, matches!(a.verb, Verb::Insert));
        }
        if matches!(a.verb, Verb::Trial) {
            return self.start_trial(&a);
        }
        if matches!(a.verb, Verb::Strike | Verb::Shoot) {
            return self.fight(&a);
        }
        let owner = self.participant.as_ref()?;
        let i = self.aimed(&a)?;
        let t = &self.sim.cycles[&self.instance];
        let m = &t.mobs[i];
        let k = self.kind(&m.kind);
        let c = k.care.as_ref()?;
        if t.tick < m.ready {
            return None;
        }
        let ready = t.tick.checked_add(u64::from(c.wait))?;
        let mut child = None;
        let (cost, goods) = match a.verb {
            Verb::Tame if m.owner.is_none() => (&c.food, None),
            Verb::Trade if m.owner.as_ref() == Some(owner) && m.stock > 0 => {
                (&c.price, Some(&c.goods))
            }
            Verb::Breed
                if m.owner.as_ref() == Some(owner)
                    && t.mobs.iter().filter(|v| v.kind == k.id).count() < k.cap =>
            {
                let at = flow::around(m.at)[1..5].iter().copied().find(|&b| {
                    self.world.get(Block(b)) == Ok(None)
                        && self.block_name(flow::around(b)[0]) == Some(&k.ground)
                        && b != self.actor.body.origin().0.0
                        && !t.mobs.iter().any(|v| v.at == b)
                })?;
                child = Some(Mob {
                    motion: Locomotion::default(),
                    at,
                    owner: Some(owner.clone()),
                    serial: t.serial.checked_add(1)?,
                    kind: m.kind.clone(),
                    hp: k.hp,
                    ready,
                    stock: c.stock,
                });
                (&c.food, None)
            }
            _ => return None,
        };
        let bag = self.perform_cost(a.slot, cost, goods)?;
        let t = self.sim.cycles.get_mut(&self.instance)?;
        let m = &mut t.mobs[i];
        m.owner = Some(owner.clone());
        m.ready = ready;
        if matches!(a.verb, Verb::Trade) {
            m.stock -= 1;
        }
        if let Some(v) = child {
            t.serial = v.serial;
            t.mobs.push(v);
        }
        self.items.backpack = bag;
        Some(())
    }
}
#[cfg(test)]
mod care_tests {
    use super::*;
    use flow::tests::*;
    pub(super) fn arrange(p: &mut Play) {
        while p.stream() {}
        assert!(p.bind_actor("player/local"));
        let [x, y, z] = p.actor.body.origin().0.0;
        let g = p.materials.initial[&p.game.layers.top];
        for i in 1..=4 {
            put(p, [x + i, y - 1, z], Some(g));
            for h in 0..2 {
                put(p, [x + i, y + h, z], None);
            }
        }
        let k = &p.game.fauna.as_ref().unwrap()[0];
        let c = k.care.as_ref().unwrap();
        p.items.backpack = vec![
            Some(c.food.clone()),
            Some(c.food.clone()),
            Some(c.price.clone()),
        ];
        let t = p.sim.cycles.entry(p.instance.clone()).or_default();
        t.serial = 1;
        t.mobs.push(Mob {
            motion: Locomotion::default(),
            at: [x + 2, y, z],
            serial: 1,
            kind: k.id.clone(),
            hp: k.hp,
            owner: None,
            stock: c.stock,
            ready: 0,
        });
    }
    pub(super) fn act(p: &mut Play, verb: &str, slot: usize) -> String {
        p.command(
            p.epoch(),
            &serde_json::json!({"verb":verb,"slot":slot,"yaw":0,"pitch":-0.5}).to_string(),
        )
    }
    #[test]
    fn delayed_aim_uses_recorded_serial_and_expires() {
        for delay in [2, 5] {
            let mut p = other();
            arrange(&mut p);
            assert!(p.admit("test", "player/peer", "1", "", true));
            p.pose_for("player/peer", "1", f32::NAN).unwrap();
            p.sim.cycles.get_mut(&p.instance).unwrap().mobs[0].at[2] += 1;
            assert!(p.strike_target(0., -0.48).is_none());
            p.clock = delay;
            let q = serde_json::json!({"scope":p.instance(),"n":1,"tick":0,"action":"strike"});
            assert_eq!(
                p.order("player/peer", "1", &q.to_string()),
                if delay == 2 { "ok" } else { "rejected" }
            );
        }
    }
    #[test]
    fn combat_departure_retires_aim_and_movement_without_undoing_damage() {
        let mut p = other();
        arrange(&mut p);
        let key = "player/peer";
        let power = p.game.combat.as_ref().unwrap().melee;
        p.sim.cycles.get_mut(&p.instance).unwrap().mobs[0].hp = power + 1;
        assert!(p.admit("test", key, "1", "", true));
        let pose = p.pose_for(key, "1", f32::NAN).unwrap();
        let drive =
            r#"{"seq":1,"tick":0,"yaw":0,"pitch":-0.48,"forward":1,"right":0,"jump":false}"#;
        assert!(p.drive(key, "1", drive));
        let scope = p.instance();
        let strike = |n, tick| {
            serde_json::json!({"scope":scope,"n":n,"tick":tick,"action":"strike"}).to_string()
        };
        assert_eq!(p.order(key, "1", &strike(1, 0)), "ok");
        let until = p.sim.cycles[&p.instance].swing;
        assert!(until > p.sim.cycles[&p.instance].tick);
        p.depart(key, "1");
        assert!(p.visitors().is_empty());
        assert_eq!(p.last_order(key, "1"), None);
        assert!(!p.drive(key, "1", drive));
        assert_eq!(p.order(key, "1", &strike(2, 0)), "denied");
        p.party_tick(true);
        assert!(p.admit("test", key, "2", "", true));
        assert_eq!(p.last_order(key, "2"), Some(1));
        assert_eq!(p.order(key, "2", &strike(1, 0)), "ok");
        assert_eq!(p.order(key, "2", &strike(2, 0)), "rejected");
        let now = p.pose_for(key, "2", f32::NAN).unwrap();
        let parse = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        assert_eq!(parse(&pose)["eye"], parse(&now)["eye"]);
        assert_eq!(parse(&now)["ack"], 0);
        assert_eq!(p.sim.cycles[&p.instance].swing, until);
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].hp, 1);
        assert_eq!(p.order(key, "2", &strike(3, 1)), "busy");
        p.clock += 1;
        p.pose_for(key, "2", f32::NAN).unwrap();
        assert_eq!(p.order(key, "2", &strike(3, 2)), "rejected");
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].hp, 1);
        assert_eq!(p.last_order(key, "2"), Some(3));
    }
    #[test]
    fn owner_stock_wait_and_cost() {
        let mut p = other();
        arrange(&mut p);
        assert_eq!(act(&mut p, "tame", 0), "ok");
        let original = p.region("simulation").unwrap();
        let copy = p.shared_simulation(&original).unwrap();
        assert!(!copy.contains("player/local"));
        assert!(p.decode_sim(&copy).is_some());
        assert_eq!(p.region("simulation").unwrap(), original);
        assert_eq!(act(&mut p, "breed", 1), "rejected");
        let mut p = reload(&mut p, other());
        assert!(p.bind_actor("player/local"));
        assert_eq!(act(&mut p, "trade", 2), "rejected");
        p.sim.cycles.get_mut(&p.instance).unwrap().mobs[0].ready = 0;
        assert_eq!(act(&mut p, "breed", 1), "ok");
        assert!(p.items.backpack[1].is_none());
        p.sim.cycles.get_mut(&p.instance).unwrap().mobs[0].ready = 0;
        assert_eq!(act(&mut p, "trade", 2), "ok");
        assert_eq!(act(&mut p, "trade", 2), "rejected");
        let mut q = reload(&mut p, other());
        assert_eq!(q.sim.cycles[&q.instance].mobs[0].stock, 3);
        assert_eq!(q.sim.cycles[&q.instance].mobs.len(), 2);
        assert!(q.bind_actor("player/other"));
        q.sim.cycles.get_mut(&q.instance).unwrap().mobs[0].ready = 0;
        q.items.backpack[2] = Some(
            q.game.fauna.as_ref().unwrap()[0]
                .care
                .as_ref()
                .unwrap()
                .price
                .clone(),
        );
        assert_eq!(act(&mut q, "trade", 2), "rejected");
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Combat {
    melee: u16,
    shot: u16,
    cooldown: u16,
    pub ammo: Stack,
    pub guard: u16,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Shot {
    pub pos: [i64; 3],
    velocity: Velocity,
    life: u8,
}
impl Play {
    fn damage_mob(&mut self, i: usize, power: u16) -> Option<()> {
        let m = self.sim.cycles.get(&self.instance)?.mobs.get(i)?;
        if power >= m.hp {
            let kind = self.kind(&m.kind);
            let drops = [Some(kind.drop.clone()), kind.extra_drop.clone()];
            let won = self.kind(&m.kind).trial.is_some();
            self.loot(m.at, drops)?;
            self.sim.cycles.get_mut(&self.instance)?.won |= won;
            self.sim.cycles.get_mut(&self.instance)?.mobs.remove(i);
        } else {
            self.sim.cycles.get_mut(&self.instance)?.mobs[i].hp -= power;
        }
        Some(())
    }
    pub(super) fn strike_target(&self, yaw: f32, pitch: f32) -> Option<u64> {
        let index = self.aimed(&Aim {
            verb: Verb::Strike,
            yaw,
            pitch,
            slot: 0,
        })?;
        Some(self.sim.cycles[&self.instance].mobs[index].serial)
    }
    pub(super) fn delayed_strike(&mut self, serial: u64) -> Option<()> {
        if self.dead() || !self.permit().use_items {
            return None;
        }
        let c = self.game.combat.as_ref()?;
        let t = self.sim.cycles.get(&self.instance)?;
        let index = t.mobs.iter().position(|m| m.serial == serial)?;
        let at = t.mobs[index].at;
        let eye = self.eye();
        let distance = t.mobs[index]
            .position()
            .iter()
            .zip(eye)
            .map(|(a, b)| (*a as f32 + 0.5 - b).powi(2))
            .sum::<f32>();
        if t.swing > t.tick || distance > 16. || !self.loaded.contains(&Block(at).into()) {
            return None;
        }
        let until = t.tick.checked_add(u64::from(c.cooldown))?;
        self.damage_mob(index, c.melee)?;
        self.sim.cycles.get_mut(&self.instance)?.swing = until;
        self.sim.dirty = true;
        Some(())
    }
    fn fight(&mut self, a: &Aim) -> Option<()> {
        let c = self.game.combat.as_ref()?;
        let t = self.sim.cycles.get(&self.instance)?;
        if t.swing > t.tick {
            return None;
        }
        let until = t.tick.checked_add(u64::from(c.cooldown))?;
        if matches!(a.verb, Verb::Strike) {
            self.damage_mob(self.aimed(a)?, c.melee)?;
        } else {
            if t.shot.is_some() {
                return None;
            }
            let bag = self.perform_cost(a.slot, &c.ammo, None)?;
            let eye = self.eye();
            let pos = std::array::from_fn(|j| (eye[j] * 1024.) as i64);
            let velocity = Velocity::from_speed(direction(a.yaw, a.pitch).map(|n| n * 30.));
            self.sim.cycles.get_mut(&self.instance)?.shot = Some(Shot {
                pos,
                velocity,
                life: 64,
            });
            self.items.backpack = bag;
        }
        self.sim.cycles.get_mut(&self.instance)?.swing = until;
        Some(())
    }
    pub(super) fn projectile(&mut self) {
        let Some(mut shot) = self.sim.cycles.get_mut(&self.instance).unwrap().shot.take() else {
            return;
        };
        let scale = i64::from(UNIT);
        let at = Block(shot.pos.map(|v| v.div_euclid(scale)));
        let forces = self.environment(at).forces(&self.game.physics, false);
        let velocity = shot.velocity.advance(forces, [0.; 3]);
        let delta = velocity.delta();
        let mut body = Aabb::new(at, shot.pos.map(|v| v.rem_euclid(scale) as i32), [1; 3]).unwrap();
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        let space = Space {
            world: &self.world,
            shapes: &self.shapes,
        };
        for half in 0..2 {
            let step = delta.map(|v| if half == 0 { v / 2 } else { v - v / 2 });
            let Ok(next) = space.move_body(body, step, 0) else {
                return;
            };
            if next.moved != step {
                return;
            }
            body = next.body;
            shot.pos = std::array::from_fn(|j| shot.pos[j] + i64::from(step[j]));
            shot.life -= 1;
            if let Some(i) = t.mobs.iter().position(|v| v.body().intersects(body)) {
                let _ = self.damage_mob(i, self.game.combat.as_ref().unwrap().shot);
                return;
            }
            if shot.life == 0 {
                return;
            }
        }
        shot.velocity = velocity.after_motion(delta, false);
        t.shot = Some(shot);
    }
}
#[cfg(test)]
mod combat_tests {
    use super::care_tests::*;
    use super::*;
    use flow::tests::*;
    #[test]
    fn blocked_shots_and_single_kill_after_reload() {
        let mut p = other();
        arrange(&mut p);
        let [x, y, z] = p.actor.body.origin().0.0;
        let wall = [x + 1, y + 1, z];
        let g = p.materials.initial[&p.game.layers.top];
        put(&mut p, wall, Some(g));
        assert_eq!(act(&mut p, "strike", 0), "rejected");
        assert_eq!(act(&mut p, "shoot", 2), "ok");
        tick(&mut p, 24);
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].hp, 6);
        put(&mut p, wall, None);
        assert_eq!(act(&mut p, "strike", 0), "ok");
        assert_eq!(act(&mut p, "strike", 0), "rejected");
        tick(&mut p, 24);
        assert_eq!(act(&mut p, "shoot", 2), "ok");
        tick(&mut p, 1);
        let mut p = reload(&mut p, other());
        tick(&mut p, 12);
        assert!(p.sim.cycles[&p.instance].mobs.is_empty());
        let mut p = reload(&mut p, other());
        tick(&mut p, 6);
        assert!(p.inventory_action(r#"{"pickup":0}"#));
        assert!(!p.inventory_action(r#"{"pickup":0}"#));
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Trial {
    pub cost: Stack,
    threshold: u16,
    rage: u16,
    pub tint: u32,
}
impl Kind {
    pub fn phase(&self, m: &Mob) -> Option<&Trial> {
        self.trial.as_ref().filter(|v| m.hp <= v.threshold)
    }
}
impl Play {
    fn start_trial(&mut self, a: &Aim) -> Option<()> {
        let hit = self.pick(a.yaw, a.pitch)?;
        if hit.normal != [0, 1, 0] {
            return None;
        }
        let k = self
            .game
            .fauna
            .iter()
            .flatten()
            .find(|k| k.trial.is_some())?;
        let at = flow::around(hit.block.0)[5];
        let t = self.sim.cycles.get(&self.instance)?;
        if t.won
            || t.mobs.iter().any(|v| v.kind == k.id || v.at == at)
            || self.block_name(hit.block.0) != Some(&k.ground)
            || self.world.get(Block(at)) != Ok(None)
            || at == self.actor.body.origin().0.0
        {
            return None;
        }
        let bag = self.perform_cost(a.slot, &k.trial.as_ref()?.cost, None)?;
        let mob = Mob {
            motion: Locomotion::default(),
            kind: k.id.clone(),
            hp: k.hp,
            serial: t.serial.checked_add(1)?,
            owner: None,
            at,
            ready: 0,
            stock: 0,
        };
        let t = self.sim.cycles.get_mut(&self.instance)?;
        t.serial = mob.serial;
        t.mobs.push(mob);
        self.items.backpack = bag;
        Some(())
    }
    pub(super) fn end_trials(&mut self) {
        if let Some(k) = self.game.fauna.iter().flatten().find(|k| k.trial.is_some()) {
            for t in self.sim.cycles.values_mut() {
                let n = t.mobs.len();
                t.mobs.retain(|m| m.kind != k.id);
                self.sim.dirty |= n != t.mobs.len();
            }
        }
    }
}
#[cfg(test)]
mod trial_tests {
    use super::care_tests::*;
    use super::*;
    use flow::tests::*;
    #[test]
    fn survival_recovery_ends_trial_and_retry_spends_the_recovered_item() {
        let mut p = Play::new(42, false);
        arrange(&mut p);
        p.sim.cycles.get_mut(&p.instance).unwrap().mobs.clear();
        let start = |p: &mut Play| {
            p.command(
                p.epoch(),
                r#"{"verb":"trial","yaw":0,"pitch":-0.65,"slot":0}"#,
            )
        };
        assert_eq!(start(&mut p), "ok");
        p.hurt(1000);
        assert_eq!(start(&mut p), "rejected");
        assert_eq!(p.command(p.epoch(), r#""respawn""#), "ok");
        assert!(p.sim.cycles[&p.instance].mobs.is_empty());
        assert_eq!(start(&mut p), "rejected");
        assert!(p.inventory_action(r#"{"pickup":0}"#));
        assert_eq!(start(&mut p), "ok");
        assert!(p.items.backpack[0].is_none());
    }
    #[test]
    fn preparation_retry_phase_and_persistent_reward() {
        for make in [other as fn() -> Play, || Play::new(42, true)] {
            let mut p = make();
            arrange(&mut p);
            p.sim.cycles.get_mut(&p.instance).unwrap().mobs.clear();
            let start = |p: &mut Play| {
                p.command(
                    p.epoch(),
                    r#"{"verb":"trial","yaw":0,"pitch":-0.65,"slot":0}"#,
                )
            };
            assert_eq!(start(&mut p), "ok");
            assert_eq!(start(&mut p), "rejected");
            p.end_trials();
            assert_eq!(start(&mut p), "rejected");
            p.items.backpack.swap(0, 1);
            assert_eq!(start(&mut p), "ok");
            for n in 1..=4 {
                assert_eq!(act(&mut p, "strike", 0), "ok");
                if n == 1 {
                    let m = &p.sim.cycles[&p.instance].mobs[0];
                    assert_eq!(
                        p.kind(&m.kind).phase(m).is_some(),
                        p.game.fauna.as_ref().unwrap().len() == 2
                    );
                }
                if n == 2 {
                    let m = &p.sim.cycles[&p.instance].mobs[0];
                    assert!(p.kind(&m.kind).phase(m).is_some());
                    p = reload(&mut p, make());
                }
                if n < 4 {
                    tick(&mut p, 24);
                }
            }
            let mut q = reload(&mut p, make());
            assert!(q.sim.cycles[&q.instance].won);
            q.items.backpack[0] = Some(
                q.game
                    .fauna
                    .as_ref()
                    .unwrap()
                    .last()
                    .unwrap()
                    .trial
                    .as_ref()
                    .unwrap()
                    .cost
                    .clone(),
            );
            assert_eq!(start(&mut q), "rejected");
            assert!(q.inventory_action(r#"{"pickup":0}"#));
            assert!(!q.inventory_action(r#"{"pickup":0}"#));
        }
    }
}

#[cfg(test)]
mod buoyancy_tests {
    use super::*;
    use flow::tests::{reload, tick};

    #[test]
    fn fauna_fall_when_unsupported_and_float_as_living_bodies() {
        for (id, sign) in [
            (None, -1.),
            (Some("craftverse:block:water"), -1.),
            (Some("craftverse:block:lava"), 1.),
        ] {
            let mut p = Play::new(42, true);
            care_tests::arrange(&mut p);
            let [x, y, z] = p.spawn_point.0;
            let v = id.map(|name| p.voxel(p.materials.initial[name]));
            let commit = p
                .world
                .edit((4..=14).map(|h| (Block([x, y + h, z]), v)))
                .unwrap();
            p.record_commit(commit);
            let mob = &mut p.sim.cycles.get_mut(&p.instance).unwrap().mobs[0];
            mob.at = [x, y + 10, z];
            mob.owner = Some("player/local".to_string());
            tick(&mut p, 45);
            let position = |p: &Play| p.sim.cycles[&p.instance].mobs[0].position()[1];
            let moved = (position(&p) - (y + 10) as f64) * sign;
            if id.is_some() {
                assert!((0.04..0.2).contains(&moved));
            } else {
                assert!(moved > 2.);
            }
            let mut q = reload(&mut p, Play::new(42, true));
            tick(&mut p, 12);
            tick(&mut q, 12);
            assert_eq!(position(&p), position(&q));
        }
    }

    #[test]
    fn underwater_projectile_slows_and_rises_instead_of_hitting_liquid() {
        let mut p = flow::tests::other();
        care_tests::arrange(&mut p);
        let [x, y, z] = p.spawn_point.0;
        let water = p.voxel(p.materials.liquid);
        let commit = p
            .world
            .edit((0..4).map(|dx| (Block([x + dx, y + 1, z]), Some(water))))
            .unwrap();
        p.record_commit(commit);
        assert_eq!(
            p.command(p.epoch(), r#"{"verb":"shoot","slot":2,"yaw":0,"pitch":0}"#),
            "ok"
        );
        let position = |p: &Play| p.sim.cycles[&p.instance].shot.as_ref().unwrap().pos;
        let start = position(&p);
        tick(&mut p, 24);
        let end = position(&p);
        assert!((UNIT as i64..3 * i64::from(UNIT)).contains(&(end[0] - start[0])));
        assert!(end[1] > start[1]);
    }
}

#[test]
fn powder_snow_chills_living_mobs_and_grazers_drop_leather_with_their_regular_loot() {
    let mut p = Play::new(42, false);
    care_tests::arrange(&mut p);
    let at = p.sim.cycles[&p.instance].mobs[0].at;
    let snow = p.materials.initial["craftverse:block:powder_snow"];
    flow::tests::put(&mut p, at, Some(snow));
    let hp = p.sim.cycles[&p.instance].mobs[0].hp;
    for _ in 0..420 {
        p.move_mobs();
    }
    assert_eq!(p.sim.cycles[&p.instance].mobs[0].hp, hp - 1);
    let before = p.items.workshop.clone();
    for _ in 0..255 {
        p.loot(at, [p.items.backpack[0].clone(), None]).unwrap();
    }
    let full = p.items();
    assert!(p.damage_mob(0, hp).is_none());
    assert_eq!(p.items(), full);
    assert_eq!(p.sim.cycles[&p.instance].mobs[0].hp, hp - 1);
    p.items.workshop = before;
    p.damage_mob(0, hp).unwrap();
    let drops = serde_json::to_value(&p.items.workshop).unwrap();
    assert_eq!(drops["ground"][0]["stack"]["item"], "craftverse:item:bulb");
    assert_eq!(
        drops["ground"][1]["stack"]["item"],
        "craftverse:item:leather"
    );
}

#[test]
fn brittle_ice_also_cracks_under_grounded_mobs() {
    let mut p = Play::new(42, false);
    care_tests::arrange(&mut p);
    let [x, y, z] = p.sim.cycles[&p.instance].mobs[0].at;
    let at = [x, y - 1, z];
    let ice = p.materials.initial["craftverse:block:brittle_ice"];
    flow::tests::put(&mut p, at, Some(ice));
    p.move_mobs();
    p.move_mobs();
    let v = p.world.get(Block(at)).unwrap().unwrap();
    assert_eq!(
        p.materials.entries[v.id.index() as usize].state.properties["age"],
        "1"
    );
    assert_eq!(p.sim.cycles[&p.instance].pressure, [(at, 72)]);
}
