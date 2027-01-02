mod contact;
mod streams;
use super::*;
use craftverse_engine::world::Cell;
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fluid {
    pub(super) volume: u8,
    interval: u64,
    #[serde(default)]
    pub(super) renewable: bool,
    pub(super) contact: Option<contact::Contact>,
}
impl Fluid {
    pub fn valid(&self) -> bool {
        (2..=16).contains(&self.volume)
            && (1..=600).contains(&self.interval)
            && self
                .contact
                .as_ref()
                .is_none_or(|c| self.renewable && c.valid())
    }
}
pub(super) fn around([x, y, z]: [i64; 3]) -> [[i64; 3]; 6] {
    [
        [x, y - 1, z],
        [x + 1, y, z],
        [x - 1, y, z],
        [x, y, z + 1],
        [x, y, z - 1],
        [x, y + 1, z],
    ]
}
impl Play {
    pub(super) fn valid_at(&self, id: &StableId, at: [i64; 3]) -> bool {
        at.iter().all(|a| a.unsigned_abs() < 1 << 30)
            && self
                .destination(id)
                .is_some_and(|d| d.bounds.contains(Block(at)))
    }
    pub(super) fn valid_water(&self, id: &StableId, t: &climate::Cycle) -> bool {
        let Some(f) = &self.game.fluid else {
            return t.water.is_empty() && t.secondary.is_empty();
        };
        let mut unique = BTreeSet::new();
        let mut valid = |cells: &[([i64; 3], u8)], max| {
            cells.len() <= 512
                && cells.iter().all(|&(a, n)| {
                    self.valid_at(id, a) && unique.insert(a) && (1..=max).contains(&n)
                })
        };
        valid(&t.water, f.volume) && valid(&t.secondary, f.contact.as_ref().map_or(0, |c| c.volume))
    }

    pub(super) fn track_water(&mut self, b: Block, cell: Cell) {
        let Some(f) = &self.game.fluid else { return };
        let index = cell.map(|v| v.id.index() as usize);
        let primary = index == Some(self.materials.liquid);
        let secondary = f
            .contact
            .as_ref()
            .filter(|c| index == Some(self.materials.initial[&c.other]));
        if !primary && secondary.is_none() && !self.sim.cycles.contains_key(&self.instance) {
            return;
        }
        let t = self.sim.cycles.entry(self.instance.clone()).or_default();
        let old = t.water.len() + t.secondary.len();
        t.water.retain(|(a, _)| *a != b.0);
        t.secondary.retain(|(a, _)| *a != b.0);
        if primary {
            t.water.push((b.0, f.volume))
        } else if let Some(c) = secondary {
            t.secondary.push((b.0, c.volume));
        }
        self.sim.dirty |=
            primary || secondary.is_some() || old != t.water.len() + t.secondary.len();
    }

    pub(super) fn fluid_full(&self, v: Voxel) -> bool {
        let Some(t) = self.sim.cycles.get(&self.instance) else {
            return false;
        };
        let i = v.id.index() as usize;
        (i == self.materials.liquid && t.water.len() >= 512)
            || (t.secondary.len() >= 512
                && self
                    .contact()
                    .is_some_and(|c| i == self.materials.initial[&c.other]))
    }

    pub(super) fn partial_fluid(&self, at: Block) -> bool {
        let Some(f) = &self.game.fluid else {
            return false;
        };
        let Some(t) = self.sim.cycles.get(&self.instance) else {
            return false;
        };
        let id = self.block_name(at.0);
        (id == Some(&self.game.layers.liquid)
            && t.water.iter().any(|&(pos, n)| pos == at.0 && n < f.volume))
            || f.contact.as_ref().is_some_and(|c| {
                id == Some(&c.other)
                    && t.secondary
                        .iter()
                        .any(|&(pos, n)| pos == at.0 && n < c.volume)
            })
    }

    pub(super) fn absorb_on_placement(&mut self, at: Block) {
        if !self.rules.catalog.has_absorbents() {
            return;
        }
        let Some(id) = self.block_name(at.0) else {
            return;
        };
        if let Some(dry) = self.rules.catalog.dry_on_placement(id, &self.instance) {
            let dry = self.voxel(self.materials.initial[dry]);
            if let Ok(commit) = self.world.edit([(at, Some(dry))]) {
                self.record_commit(commit);
            }
        } else if id == &self.game.layers.liquid {
            self.absorb_near(at);
        } else {
            self.absorb(at);
        }
    }

    fn absorb_near(&mut self, water: Block) {
        for pos in around(water.0) {
            if self.block_name(water.0) != Some(&self.game.layers.liquid) {
                break;
            }
            self.absorb(Block(pos));
        }
    }

    fn absorb(&mut self, at: Block) {
        let Some(rule) = self
            .block_name(at.0)
            .and_then(|id| self.rules.catalog.absorbent(id))
        else {
            return;
        };
        let mut frontier = std::collections::VecDeque::from([(at, 0)]);
        let mut water = BTreeSet::new();
        'search: while let Some((cell, depth)) = frontier.pop_front() {
            for pos in around(cell.0) {
                if self.block_name(pos) != Some(&self.game.layers.liquid) || !water.insert(pos) {
                    continue;
                }
                if water.len() == usize::from(rule.capacity) {
                    break 'search;
                }
                if depth + 1 < rule.radius {
                    frontier.push_back((Block(pos), depth + 1));
                }
            }
        }
        if water.is_empty() {
            return;
        }
        let wet = self.voxel(self.materials.initial[&rule.wet]);
        let changes =
            std::iter::once((at, Some(wet))).chain(water.iter().map(|&pos| (Block(pos), None)));
        if let Ok(commit) = self.world.edit(changes) {
            if let Some(cycle) = self.sim.cycles.get_mut(&self.instance) {
                let before = cycle.water.len();
                cycle.water.retain(|(pos, _)| !water.contains(pos));
                self.sim.dirty |= before != cycle.water.len();
            }
            self.record_commit(commit);
        }
    }

    pub(super) fn flow(&mut self) {
        self.primary_flow();
        let Some(c) = self.contact() else { return };
        let t = &self.sim.cycles[&self.instance];
        if !t.secondary.is_empty() && t.tick.is_multiple_of(c.interval) {
            self.source_flow(self.materials.initial[&c.other], c.volume, false);
        }
    }

    fn primary_flow(&mut self) {
        let Some(f) = &self.game.fluid else { return };
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        if t.water.is_empty() || !t.tick.is_multiple_of(f.interval) {
            return;
        }
        if f.renewable {
            self.source_flow(self.materials.liquid, f.volume, true);
            return;
        }
        let mut cells = std::mem::take(&mut t.water);
        let mut arrivals = Vec::new();
        let n = cells.len().min(32);
        let v = self.voxel(self.materials.liquid);
        for (at, mut volume) in cells.drain(..n).collect::<Vec<_>>() {
            let b = Block(at);
            if !self.loaded.contains(&b.into()) {
                cells.push((at, volume));
                continue;
            }
            if self.world.get(b) != Ok(Some(v)) {
                continue;
            }
            let targets = around(at);
            let below = Block(targets[0]);
            if self.flow_into(below, Some(b), v).is_some() {
                arrivals.push(below);
                cells.push((below.0, volume));
                continue;
            }
            if volume > 1 && cells.len() + n < 512 {
                for &dest in &targets[1..5] {
                    if volume <= 1 || cells.len() + n >= 512 {
                        break;
                    }
                    let next = Block(dest);
                    if self.flow_into(next, None, v).is_some() {
                        arrivals.push(next);
                        cells.push((dest, 1));
                        volume -= 1;
                    }
                }
            }
            cells.push((at, volume))
        }
        self.sim.cycles.get_mut(&self.instance).unwrap().water = cells;
        // Process only newly arrived cells after restoring the complete volume ledger.
        for at in arrivals {
            if self.rules.catalog.has_absorbents() {
                self.absorb_near(at);
            }
            self.fluid_contact(at);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub fn other() -> Play {
        Play::open(42, true, &ecology::tests::selection().to_string()).unwrap()
    }
    pub fn tick(p: &mut Play, n: usize) {
        for _ in 0..n {
            p.advance_simulation();
        }
    }
    pub fn reload(p: &mut Play, mut q: Play) -> Play {
        for key in p.take_regions() {
            let bytes = p.region(&key).unwrap();
            assert!(q.restore_region(&key, &bytes), "{key}");
        }
        assert!(q.restore_items(&p.items()));
        assert!(q.restore_player(&p.player()));
        while q.stream() {}
        q
    }
    pub fn put(p: &mut Play, at: [i64; 3], index: Option<usize>) {
        let cell = index.map(|i| p.voxel(i));
        let b = Block(at);
        let c = p.world.edit([(b, cell)]).unwrap();
        p.track_water(b, cell);
        p.record_commit(c);
    }
    #[test]
    fn two_liquids_cross_seams_without_creating_volume() {
        // Exercise the finite-volume contract with both material sets.
        for make in [other as fn() -> Play, || {
            let mut p = Play::new(42, true);
            let fluid = p.game.fluid.as_mut().unwrap();
            fluid.renewable = false;
            fluid.contact = None;
            assert!(fluid.valid());
            p
        }] {
            let mut p = make();
            while p.stream() {}
            let [x, y, z] = p.spawn_point.0;
            let x = x.div_euclid(16) * 16 + 15;
            let y = y + 17;
            let rock = p.materials.initial[&p.game.layers.base];
            let liquid = p.materials.liquid;
            for a in x - 3..=x + 3 {
                for b in z - 3..=z + 3 {
                    put(&mut p, [a, y - 1, b], Some(rock));
                    put(&mut p, [a, y, b], None);
                }
            }
            put(&mut p, [x - 1, y, z], Some(rock));
            put(&mut p, [x, y, z], Some(liquid));
            tick(&mut p, 12);
            assert_eq!(p.world.get(Block([x + 1, y, z])), Ok(Some(p.voxel(liquid))));
            assert_eq!(p.world.get(Block([x - 1, y, z])), Ok(Some(p.voxel(rock))));
            let mut q = reload(&mut p, make());
            tick(&mut q, 120);
            let water = &q.sim.cycles[&q.instance].water;
            assert_eq!(water.iter().map(|v| v.1).sum::<u8>(), 8);
            assert_eq!(water.len(), 4);
            put(&mut q, [x - 1, y, z], None);
            tick(&mut q, 24);
            assert_eq!(q.sim.cycles[&q.instance].water.len(), 5);
            assert_eq!(
                q.sim.cycles[&q.instance]
                    .water
                    .iter()
                    .map(|v| v.1)
                    .sum::<u8>(),
                8
            );
        }
    }
}
