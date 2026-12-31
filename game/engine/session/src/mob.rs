use super::*;
use craftverse_engine::inventory::Stack;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Kind {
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
                    && k.light[0] <= k.light[1]
                    && k.light[1] <= 100
                    && (1..=8).contains(&k.cap)
                    && k.hp > 0
                    && k.color <= 0xffffff
                    && r.catalog.valid(&k.drop)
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
                            && (1..=k.hp).contains(&m.hp)
                            && t.mobs.iter().filter(|v| v.kind == k.id).count() <= k.cap
                    })
            })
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
