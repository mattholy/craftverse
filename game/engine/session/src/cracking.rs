//! Age is a block state. The shared world clock stores contact and thaw delays.
use super::*;
use flow::around;

const MAX_CONTACTS: usize = 512;
impl Play {
    pub(super) fn valid_crack_timers(&self, id: &StableId, cycle: &climate::Cycle) -> bool {
        let mut seen = BTreeSet::new();
        for (thaw, timers) in [(false, &cycle.pressure), (true, &cycle.frost)] {
            if timers.is_empty() {
                continue;
            }
            let max = self
                .rules
                .catalog
                .reactions()
                .filter(|r| r.thaw == thaw)
                .filter_map(|r| r.cracking.as_ref().map(|c| c.interval))
                .max()
                .unwrap_or(0);
            if timers.len() > MAX_CONTACTS
                || !timers.iter().all(|&(at, n)| {
                    self.valid_at(id, at) && seen.insert(at) && (1..=max).contains(&n)
                })
            {
                return false;
            }
        }
        true
    }

    pub(super) fn track_cracks(&mut self, commit: &craftverse_engine::world::Commit) {
        if let Some(cycle) = self.sim.cycles.get_mut(&self.instance) {
            for timers in [&mut cycle.pressure, &mut cycle.frost] {
                let before = timers.len();
                timers.retain(|(pos, _)| !commit.changes.contains_key(&Block(*pos)));
                self.sim.dirty |= timers.len() != before;
            }
        }
        for (at, change) in &commit.changes {
            let Some(cell) = change.after else { continue };
            let state = &self.materials.entries[cell.id.index() as usize].state;
            let Some(delay) = self
                .rules
                .catalog
                .reaction(&state.id)
                .filter(|r| r.thaw)
                .and_then(|r| r.cracking.as_ref())
            else {
                continue;
            };
            let cycle = self.sim.cycles.entry(self.instance.clone()).or_default();
            if cycle.frost.len() < MAX_CONTACTS {
                let [x, y, z] = at.0;
                let roll = self.generator.draw(cycle.tick ^ y as u64 ^ 0xf1057, x, z);
                cycle.frost.push((at.0, delay.delay(roll)));
                self.sim.dirty = true;
            }
        }
    }

    pub(super) fn freeze_step(&mut self) {
        let Some(walk) = self
            .items
            .workshop
            .life
            .as_ref()
            .and_then(|life| life.feet.as_ref())
            .and_then(|s| self.rules.catalog.equipment(&s.item))
            .and_then(|e| e.frost_walk.as_ref())
        else {
            return;
        };
        if !self.permit().place || self.actor.body.origin().1[1] != 0 {
            return;
        }
        let index = self.materials.initial[&walk.block];
        let radius = i64::from(walk.radius);
        let [x, y, z] = self.body_center_at(0).0;
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if self
                    .sim
                    .cycles
                    .get(&self.instance)
                    .is_some_and(|c| c.frost.len() >= MAX_CONTACTS)
                {
                    return;
                }
                let at = Block([x + dx, y - 1, z + dz]);
                if dx * dx + dz * dz <= radius * radius
                    && self.block_name(at.0) == Some(&self.game.layers.liquid)
                    && !self.partial_fluid(at)
                    && matches!(self.world.get(Block([x + dx, y, z + dz])), Ok(None))
                {
                    self.solidify(at, index);
                }
            }
        }
    }

    pub(super) fn advance_frost(&mut self) {
        let cycle = self.sim.cycles.get_mut(&self.instance).unwrap();
        let tick = cycle.tick;
        let mut due = BTreeSet::new();
        for (pos, remaining) in &mut cycle.frost {
            if self.loaded.contains(&Block(*pos).into()) {
                *remaining -= 1;
                if *remaining == 0 {
                    due.insert(*pos);
                }
            }
        }
        for pos in due {
            // A neighbouring melt can already have advanced and rescheduled this cell.
            let cycle = self.sim.cycles.get_mut(&self.instance).unwrap();
            let Some((_, remaining)) = cycle.frost.iter_mut().find(|v| v.0 == pos && v.1 == 0)
            else {
                continue;
            };
            let at = Block(pos);
            let state = self
                .world
                .get(at)
                .ok()
                .flatten()
                .map(|v| &self.materials.entries[v.id.index() as usize].state);
            let Some((state, delay, light)) = state.and_then(|s| {
                let r = self.rules.catalog.reaction(&s.id).filter(|r| r.thaw)?;
                Some((s, r.cracking.as_ref()?, r.melt?))
            }) else {
                cycle.frost.retain(|v| v.0 != pos);
                continue;
            };
            let [x, y, z] = pos;
            *remaining = delay.delay(self.generator.draw(tick ^ y as u64 ^ 0xf1057, x, z));
            let age = state.properties["age"].parse::<u8>().unwrap();
            let Some(level) = self.light.get(at) else {
                continue;
            };
            let sky = if self.algorithm == Algorithm::Cavern {
                0
            } else {
                (self.weather_at(pos)[0] * f32::from(level.sky)).round() as u8
            };
            if level.local.max(sky) < light.saturating_sub(age) {
                continue;
            }
            let neighbours = around(pos)
                .into_iter()
                .filter(|&other| self.block_name(other) == Some(&state.id))
                .count();
            if neighbours < 4 || self.generator.draw(tick ^ y as u64, x, z).is_multiple_of(3) {
                self.advance_crack(at, true);
            }
        }
    }

    pub(super) fn freeze_sides(&mut self, at: Block) {
        let Some(id) = self.block_name(at.0) else {
            return;
        };
        let neighbours = around(at.0);
        let sides = &neighbours[1..5];
        if id == &self.game.layers.liquid {
            let result = sides.iter().find_map(|&pos| {
                let rule = self.rules.catalog.reaction(self.block_name(pos)?)?;
                Some(self.materials.initial[rule.side_freeze.as_ref()?])
            });
            if let Some(index) = result {
                self.solidify(at, index);
            }
        } else if let Some(target) = self
            .rules
            .catalog
            .reaction(id)
            .and_then(|r| r.side_freeze.as_ref())
        {
            let index = self.materials.initial[target];
            for &pos in sides {
                if self.block_name(pos) == Some(&self.game.layers.liquid) {
                    self.solidify(Block(pos), index);
                }
            }
        }
    }

    pub(super) fn press_surface(&mut self, [x, y, z]: [i64; 3], offset: i32) {
        if offset >= UNIT / 4 {
            return;
        }
        let pos = [x, y - 1, z];
        let Some(rule) = self
            .block_name(pos)
            .and_then(|id| self.rules.catalog.reaction(id))
        else {
            return;
        };
        if rule.thaw {
            return;
        }
        let Some(cracking) = &rule.cracking else {
            return;
        };
        let delay = cracking.interval;
        let cycle = self.sim.cycles.entry(self.instance.clone()).or_default();
        if cycle.pressure.len() >= MAX_CONTACTS || cycle.pressure.iter().any(|v| v.0 == pos) {
            return;
        }
        if self.advance_crack(Block(pos), true) && self.block_name(pos).is_some() {
            self.sim
                .cycles
                .get_mut(&self.instance)
                .unwrap()
                .pressure
                .push((pos, delay));
            self.sim.dirty = true;
        }
    }

    // A break can advance its neighbours once. Their own removal cannot start an unbounded chain.
    fn advance_crack(&mut self, at: Block, spread: bool) -> bool {
        let Ok(Some(old)) = self.world.get(at) else {
            return false;
        };
        let mut state = self.materials.entries[old.id.index() as usize]
            .state
            .clone();
        let Some(age) = state.properties.get_mut("age") else {
            return false;
        };
        if age != "3" {
            *age = match age.as_str() {
                "0" => "1",
                "1" => "2",
                "2" => "3",
                _ => return false,
            }
            .into();
            let Some(next) = self.materials.resolve(&state) else {
                return false;
            };
            let Ok(commit) = self.world.edit([(at, Some(next))]) else {
                return false;
            };
            self.input.material_update(&commit);
            self.record_commit(commit);
        } else {
            if self
                .rules
                .catalog
                .reaction(&state.id)
                .is_some_and(|r| r.thaw)
            {
                if !self.thaw_in_light(at, self.thaw_product(at, false)) {
                    return false;
                }
            } else if self.remove_with_attachments(&[at]).is_none() {
                return false;
            }
            if spread {
                for pos in around(at.0) {
                    if self.block_name(pos) == Some(&state.id) {
                        self.advance_crack(Block(pos), false);
                    }
                }
            }
        }
        true
    }
}
