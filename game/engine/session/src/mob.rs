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
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Mob {
    pub kind: StableId,
    owner: Option<String>,
    ready: u64,
    stock: u8,
    serial: u64,
    pub at: [i64; 3],
    hp: u16,
}

pub(super) fn register(game: &Game, r: &items::Rules) -> bool {
    let mut ids = BTreeSet::new();
    game.fauna.as_ref().is_none_or(|kinds| {
        game.climate.is_some()
            && kinds.len() <= 8
            && kinds.iter().all(|k| {
                ids.insert(&k.id)
                    && (1..=16).contains(&k.sense)
                    && (12..=240).contains(&k.stride)
                    && k.light[0] <= k.light[1]
                    && k.light[1] <= 100
                    && (1..=8).contains(&k.cap)
                    && k.hp > 0
                    && k.color <= 0xffffff
                    && r.catalog.valid(&k.drop)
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
        t.mobs.len() <= 64
            && t.mobs.iter().all(|m| {
                self.valid_at(id, m.at)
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
    pub(super) fn think(&mut self) {
        use craftverse_engine::navigation::{Navigator, Step};
        let t = &self.sim.cycles[&self.instance];
        let player = self.actor.body.origin().0.0;
        let mut occupied: BTreeSet<_> = t.mobs.iter().map(|m| m.at).collect();
        let mut moves = vec![];
        for (index, m) in t.mobs.iter().enumerate() {
            let k = self.kind(&m.kind);
            if m.owner.is_some()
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
                Mind::Chase => continue,
                Mind::Flee => {
                    let mut goal = m.at;
                    let axis = if diff[0].abs() >= diff[2].abs() { 0 } else { 2 };
                    goal[axis] += if diff[axis] >= 0 { 1 } else { -1 };
                    goal
                }
            };
            let Ok(body) = Aabb::new(Block(m.at), [160, 0, 160], [704, 960, 704]) else {
                continue;
            };
            if let Ok(plan) = Navigator::new(Block(goal), UNIT).next(&self.space(), body, 48)
                && let Step::Move(next) = plan.step
            {
                let dest = next.origin().0.0;
                if dest != player && occupied.insert(dest) {
                    moves.push((index, dest));
                }
            }
        }
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        for (i, dest) in moves {
            t.mobs[i].at = dest;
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
            (k.light[0]..=k.light[1]).contains(&light)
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
        assert!(Play::open(42, true, false, &s.to_string()).is_none());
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
            at: [x + 2, y, z],
            serial: 1,
            owner: None,
            ready: 0,
            stock: 0,
            kind: k.id.clone(),
            hp: k.hp,
        });
        p.think();
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].at[0], x + 3);
        p.think();
        assert_eq!(p.sim.cycles[&p.instance].mobs[0].at[0], x + 3);
        let k = &mut p.game.fauna.as_mut().unwrap()[0];
        k.mind = Mind::Chase;
        k.sense = 6;
        p.think();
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
                p.decode_sim(&bytes.replace(name.as_str(), "lost:absent"))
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
                    std::array::from_fn(|j| m.at[j] as f64 + 0.5 - f64::from(eye[j]));
                let along = delta.iter().zip(d).map(|(x, v)| x * v).sum::<f64>();
                let off = delta.iter().map(|x| x * x).sum::<f64>() - along * along;
                (along > 0. && along < reach && off < 0.32).then_some((i, along))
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
    fn owner_stock_wait_and_cost() {
        let mut p = other();
        arrange(&mut p);
        assert_eq!(act(&mut p, "tame", 0), "ok");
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
