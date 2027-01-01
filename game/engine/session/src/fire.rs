use super::*;
use flow::around;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fire {
    source: StableId,
    pub(super) fuel: Vec<StableId>,
    quench: StableId,
    rain: bool,
    interval: u64,
}
impl Fire {
    pub fn ids(&self) -> impl Iterator<Item = &StableId> {
        [&self.source, &self.quench].into_iter().chain(&self.fuel)
    }
    pub fn valid(&self) -> bool {
        (6..=600).contains(&self.interval)
            && (1..=32).contains(&self.fuel.len())
            && self.ids().collect::<BTreeSet<_>>().len() == self.fuel.len() + 2
    }
}
impl Play {
    pub(super) fn block_name(&self, at: [i64; 3]) -> Option<&StableId> {
        let v = self.world.get(Block(at)).ok()??;
        Some(&self.materials.entries[v.id.index() as usize].state.id)
    }
    fn combustible(&self, f: &Fire, at: [i64; 3]) -> bool {
        self.block_name(at).is_some_and(|id| f.fuel.contains(id))
            && !around(at)
                .iter()
                .any(|&a| self.block_name(a) == Some(&f.quench))
    }
    pub(super) fn ignite(&mut self, at: [i64; 3]) {
        let Some(f) = &self.game.fire else { return };
        let mut cells = vec![];
        if self.block_name(at) == Some(&f.source) {
            cells.extend(around(at).into_iter().filter(|&n| self.combustible(f, n)));
        } else if self.combustible(f, at)
            && around(at)
                .iter()
                .any(|&n| self.block_name(n) == Some(&f.source))
        {
            cells.push(at)
        }
        if cells.is_empty() && !self.sim.cycles.contains_key(&self.instance) {
            return;
        }
        let q = &mut self
            .sim
            .cycles
            .entry(self.instance.clone())
            .or_default()
            .burning;
        let old = q.len();
        q.retain(|a| *a != at);
        for a in cells {
            if q.len() < 128 && !q.contains(&a) {
                q.push(a)
            }
        }
        self.sim.dirty |= old != q.len();
    }
    pub(super) fn burn(&mut self) {
        let Some(f) = &self.game.fire else { return };
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        if t.burning.is_empty() || !t.tick.is_multiple_of(f.interval) {
            return;
        }
        let mut next = std::mem::take(&mut t.burning);
        let mut edits = vec![];
        let batch = next.len().min(8);
        let mut spread = BTreeSet::new();
        for at in next.drain(..batch).collect::<Vec<_>>() {
            if around(at)
                .iter()
                .any(|&a| !self.loaded.contains(&Block(a).into()))
            {
                next.push(at);
                continue;
            }
            if (f.rain && self.weather_at(at)[1] > 0.) || !self.combustible(f, at) {
                continue;
            }
            edits.push(Block(at));
            spread.extend(around(at).into_iter().filter(|&a| self.combustible(f, a)));
        }
        for a in spread {
            if next.len() < 128 && !next.contains(&a) && !edits.contains(&Block(a)) {
                next.push(a)
            }
        }
        if !edits.is_empty() && self.remove_with_attachments(&edits).is_none() {
            next.truncate(128 - edits.len());
            next.extend(edits.iter().map(|b| b.0));
        }
        self.sim.cycles.get_mut(&self.instance).unwrap().burning = next;
    }
}

#[test]
fn fuel_contact_barrier_and_quench() {
    use flow::tests::*;
    for mut p in [Play::new(42, true), other()] {
        while p.stream() {}
        let [x, y, z] = p.spawn_point.0;
        let pos = |i| [x + i, y + 8, z];
        let f = p.game.fire.as_mut().unwrap();
        f.rain = false;
        let (source, fuel, wet) = (
            p.materials.initial[&f.source],
            p.materials.initial[&f.fuel[0]],
            p.materials.initial[&f.quench],
        );
        let n = f.interval as usize;
        for i in [1, 2, 4, -1] {
            put(&mut p, pos(i), Some(fuel))
        }
        put(&mut p, pos(-2), Some(wet));
        put(&mut p, pos(0), Some(source));
        p.ignite(pos(0));
        assert_eq!(p.sim.cycles[&p.instance].burning, [pos(1)]);
        tick(&mut p, n);
        assert!(p.block_name(pos(1)).is_none());
        assert!(p.block_name(pos(2)).is_some());
        tick(&mut p, n);
        assert!(p.block_name(pos(2)).is_none());
        assert!(p.block_name(pos(4)).is_some() && p.block_name(pos(-1)).is_some());
    }
}
