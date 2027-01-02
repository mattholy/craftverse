//! Age is a block state. The shared world clock only stores the contact cooldown.
use super::*;
use flow::around;

const MAX_CONTACTS: usize = 512;
impl Play {
    pub(super) fn valid_pressure(&self, id: &StableId, cycle: &climate::Cycle) -> bool {
        if cycle.pressure.is_empty() {
            return true;
        }
        let max = self
            .rules
            .catalog
            .reactions()
            .filter_map(|r| r.cracking.as_ref().map(|c| c.interval))
            .max()
            .unwrap_or(0);
        let mut seen = BTreeSet::new();
        cycle.pressure.len() <= MAX_CONTACTS
            && cycle
                .pressure
                .iter()
                .all(|&(at, n)| self.valid_at(id, at) && seen.insert(at) && (1..=max).contains(&n))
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
            if self.remove_with_attachments(&[at]).is_none() {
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
