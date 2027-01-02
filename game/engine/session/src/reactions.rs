//! Host-owned material updates. Sample nearby cells without scanning loaded chunks.
use super::*;
use craftverse_engine::{
    inventory::{take, wear},
    world::Cell,
};
use flow::around;
impl Play {
    fn material_change(&self, at: Block, id: &StableId) -> Option<Vec<(Block, Cell)>> {
        let old = self.world.get(at).ok()??;
        let mut changes = Vec::new();
        let mut add = |at: Block, v: Voxel| {
            if self.port_at(at).is_some() {
                return None;
            }
            let mut state = self.materials.entries[v.id.index() as usize].state.clone();
            state.id = id.clone();
            let next = self.materials.resolve(&state)?;
            if self.shapes.shape(v) != self.shapes.shape(next) {
                return None;
            }
            changes.push((at, Some(next)));
            Some(())
        };
        if self.materials.doors.contains_key(self.block_name(at.0)?) {
            for (b, v) in self.door_pair(at)? {
                add(b, v)?;
            }
        } else {
            add(at, old)?;
        }
        Some(changes)
    }
    fn spread_cells(&self, at: Block, source: &StableId, target: &StableId) -> Vec<(Block, Cell)> {
        let [x, y, z] = at.0;
        let mut cells = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                for dy in -3..=1 {
                    let pos = [x + dx, y + dy, z + dz];
                    if self.block_name(pos) != Some(target) {
                        continue;
                    }
                    let above = Block(around(pos)[5]);
                    if self.world.get(above) == Ok(None)
                        && self.world.sees_sky(above) == Ok(true)
                        && !self.input.mining_at(Block(pos))
                        && !self.occupied_by_actor(Aabb::new(above, [0; 3], [UNIT; 3]).unwrap())
                    {
                        cells.push((Block(pos), Some(self.voxel(self.materials.initial[source]))));
                        break;
                    }
                }
            }
        }
        cells
    }
    pub(super) fn use_material(&mut self, hit: Hit, slot: usize) -> Option<&'static str> {
        let at = hit.block;
        let r = self.rules.catalog.reaction(self.block_name(at.0)?)?;
        let mut held = self.items.backpack.get(slot)?.clone();
        let item = &held.as_ref()?.item;
        let scrape = r
            .scraper
            .as_ref()
            .is_some_and(|k| self.rules.catalog.matches_tool(&held, k));
        let changes = if scrape {
            self.material_change(at, r.scraped.as_ref()?)?
        } else if Some(item) == r.wax.as_ref() {
            self.material_change(at, r.waxed.as_ref()?)?
        } else if Some(item) == r.fertilizer.as_ref() {
            self.spread_cells(at, &r.block, r.spread.as_ref()?)
        } else {
            return None;
        };
        let permit = self.permit();
        if !permit.dig
            || !permit.place
            || !permit.use_items
            || self.input.world.is_none()
            || self.input.spent
            || self.observing()
            || changes.is_empty()
            || if scrape {
                !wear(&mut held, 1)
            } else {
                take(&mut held, 1).is_none()
            }
        {
            return Some("rejected");
        }
        let Ok(commit) = self.world.edit(changes) else {
            return Some("rejected");
        };
        self.record_commit(commit);
        self.items.backpack[slot] = held;
        self.input.cancel();
        self.input.spent = true;
        Some("ok")
    }
    pub(super) fn thaw_product(&self, at: Block, broken: bool) -> Cell {
        let r = self.rules.catalog.reaction(self.block_name(at.0)?)?;
        if !r.thaw || r.evaporates.contains(&self.instance) {
            return None;
        }
        if broken {
            let below = self.world.get(Block(around(at.0)[0])).ok()??;
            if self.shapes.shape(below) != craftverse_engine::physics::Shape::Full
                && self.materials.entries[below.id.index() as usize]
                    .environment
                    .liquid
                    .is_none()
            {
                return None;
            }
        }
        Some(self.voxel(self.materials.liquid))
    }

    pub(super) fn thaw_in_light(&mut self, at: Block, cell: Cell) -> bool {
        if cell.is_some_and(|v| self.fluid_full(v)) || self.replace_supports(&[at], cell).is_none()
        {
            return false;
        }
        self.track_water(at, cell);
        self.absorb_on_placement(at);
        self.fluid_contact(at);
        self.ignite(at.0);
        true
    }

    fn material_tick(&self, at: Block, roll: usize) -> Option<Vec<(Block, Cell)>> {
        let r = self.rules.catalog.reaction(self.block_name(at.0)?)?;
        let neighbors = around(at.0);
        let above = Block(neighbors[5]);
        if !r.drips.is_empty() && self.world.get(above).ok()??.opaque {
            let [x, y, z] = at.0;
            let source = self.block_name([x, y + 2, z])?;
            let [_, empty, filled] = r.drips.iter().find(|[id, _, _]| id == source)?;
            for distance in 1..=10 {
                let pos = Block([x, y - distance, z]);
                if self.world.get(pos).ok()?.is_some() {
                    return (self.block_name(pos.0) == Some(empty))
                        .then(|| self.material_change(pos, filled))?;
                }
            }
        }
        if r.glow {
            let v = self.world.get(at).ok()??;
            let mut state = self.materials.entries[v.id.index() as usize].state.clone();
            if state.properties["lit"] == "true"
                && self.actor.body.origin().0.0 != neighbors[5]
                && !self.input.mining_at(at)
            {
                state.properties.insert("lit".into(), "false".into());
                return Some(vec![(at, Some(self.materials.resolve(&state)?))]);
            }
        }
        if let Some(next) = &r.next {
            return (roll.is_multiple_of(20)).then(|| self.material_change(at, next))?;
        }
        if r.cracking.is_some() {
            return None;
        }
        if let Some(light) = r.melt {
            return (self.light.get(at)?.local >= light)
                .then(|| vec![(at, self.thaw_product(at, false))]);
        }
        if let Some(id) = &r.dry {
            let [x, y, z] = at.0;
            if self.block_name([x, y - 2, z]) == r.catalyst.as_ref()
                && self.world.get(Block(neighbors[0])).ok()??.opaque
                && !self.occupied_by_actor(Aabb::new(at, [0; 3], [UNIT; 3]).unwrap())
            {
                return Some(vec![(at, Some(self.voxel(self.materials.initial[id])))]);
            }
        }
        if let Some(target) = &r.spread
            && r.fertilizer.is_none()
        {
            if self.world.get(above).ok()?.is_some_and(|v| {
                v.opaque
                    && !self.rules.catalog.cover_states().any(|(id, covers, _)| {
                        id == &r.block
                            && covers
                                .contains(&self.materials.entries[v.id.index() as usize].state.id)
                    })
            }) {
                return Some(vec![(
                    at,
                    Some(self.voxel(self.materials.initial[r.fade.as_ref()?])),
                )]);
            }
            if roll.is_multiple_of(6) && self.world.sees_sky(above) == Ok(true) {
                let cells = self.spread_cells(at, &r.block, target);
                return Some(vec![*cells.get((roll / 6) % cells.len().max(1))?]);
            }
        }
        if !r.buds.is_empty() {
            let pos = if r.hanging {
                if self.world.get(above).ok()??.id != self.voxel(self.materials.liquid).id {
                    return None;
                }
                neighbors[0]
            } else {
                neighbors[roll % 6]
            };
            let n = match self.world.get(Block(pos)).ok()? {
                None => 0,
                Some(_) => {
                    r.buds
                        .iter()
                        .position(|id| Some(id) == self.block_name(pos))?
                        + 1
                }
            };
            let next = self.voxel(self.materials.initial[r.buds.get(n)?]);
            return Some(vec![(Block(pos), Some(next))]);
        }
        None
    }
    pub(super) fn material_contact(&mut self) {
        let feet = self.actor.body.origin().0.0;
        let at = Block(around(feet)[0]);
        self.illuminate(at);
    }
    pub(super) fn illuminate(&mut self, at: Block) {
        if self
            .block_name(at.0)
            .and_then(|id| self.rules.catalog.reaction(id))
            .is_some_and(|r| r.glow)
            && let Ok(Some(v)) = self.world.get(at)
        {
            let mut state = self.materials.entries[v.id.index() as usize].state.clone();
            if state.properties["lit"] == "false" {
                state.properties.insert("lit".into(), "true".into());
                if let Some(next) = self.materials.resolve(&state)
                    && let Ok(c) = self.world.edit([(at, Some(next))])
                {
                    self.record_glow(at, c);
                }
            }
        }
    }
    // Natural light pulses are transient. Do not turn a generated ore into a placed ore.
    fn record_glow(&mut self, at: Block, c: craftverse_engine::world::Commit) {
        let chunk = at.into();
        let natural = !self
            .window
            .journal
            .get(&chunk)
            .is_some_and(|cells| cells.contains_key(&at));
        self.record_state_update(c);
        if natural && let Some(cells) = self.window.journal.get_mut(&chunk) {
            cells.remove(&at);
            if cells.is_empty() {
                self.window.journal.remove(&chunk);
            }
        }
    }
    pub(super) fn material_hazard(&mut self, down: i32) {
        let [x, y, z] = self.actor.body.origin().0.0;
        if down < 0
            && self.grounded
            && self
                .block_name([x, y, z])
                .and_then(|id| self.rules.catalog.reaction(id))
                .is_some_and(|r| r.tip.is_some())
        {
            self.hurt(2);
        }
        let Some(cycle) = self.sim.cycles.get(&self.instance) else {
            return;
        };
        if !cycle.tick.is_multiple_of(30) {
            return;
        }
        for offset in 1..=4 {
            let Some(id) = self.block_name([x, y - offset, z]) else {
                continue;
            };
            let Some([periodic, continuous]) = self
                .rules
                .catalog
                .reaction(id)
                .and_then(|r| r.vents.as_ref())
            else {
                break;
            };
            let source = self.block_name([x, y - offset - 1, z]);
            if source == Some(continuous)
                || (source == Some(periodic) && cycle.tick.is_multiple_of(180))
            {
                self.hurt(2);
            }
            break;
        }
    }
    pub(super) fn gas_exposure(&self) -> bool {
        let [x, y, z] = self.actor.body.origin().0.0;
        let water = &self.game.layers.liquid;
        for depth in 1..=4 {
            let bottom = [x, y - depth, z];
            if self.block_name([x, y - depth + 1, z]) != Some(water) {
                return false;
            }
            if self
                .block_name(bottom)
                .and_then(|id| self.rules.catalog.reaction(id))
                .and_then(|r| r.gas.as_ref())
                == Some(water)
            {
                return (1..=5 - depth).any(|h| self.block_name([x, y + h, z]) != Some(water));
            }
        }
        false
    }
    pub(super) fn react_materials(&mut self) {
        let tick = self.sim.cycles[&self.instance].tick;
        if !tick.is_multiple_of(10) || self.rules.catalog.reactions().next().is_none() {
            return;
        }
        let [x, y, z] = self.actor.body.origin().0.0;
        // Visit all 729 positions once per 15 seconds, preserving phase across saves.
        for i in 0..9 {
            let n = ((tick / 10) % 81 * 9 + i) * 83 % 729;
            let at = Block([
                x + (n % 9) as i64 - 4,
                y + (n / 9 % 9) as i64 - 4,
                z + (n / 81) as i64 - 4,
            ]);
            let roll = self.generator.draw(tick ^ at.0[1] as u64, at.0[0], at.0[2]);
            let Some(changes) = self.material_tick(at, roll as u32 as usize) else {
                continue;
            };
            if self
                .block_name(at.0)
                .and_then(|id| self.rules.catalog.reaction(id))
                .is_some_and(|r| r.thaw)
            {
                self.thaw_in_light(at, changes[0].1);
                continue;
            }
            if let Ok(commit) = self.world.edit(changes) {
                self.input.material_update(&commit);
                if self
                    .block_name(at.0)
                    .and_then(|id| self.rules.catalog.reaction(id))
                    .is_some_and(|r| r.glow)
                {
                    self.record_glow(at, commit);
                } else {
                    self.record_commit(commit);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::tests::put;

    #[test]
    fn material_cycles_require_their_environment() {
        let mut p = Play::new(42, false);
        let [x, y, z] = p.actor.body.origin().0.0;
        let at = Block([x, y + 6, z]);
        let above = Block(around(at.0)[5]);
        let set = |p: &mut Play, b: Block, n: &str| {
            let i = p.materials.initial[format!("craftverse:block:{n}").as_str()];
            put(p, b.0, Some(i));
        };
        let react = |p: &mut Play, roll| {
            let changes = p.material_tick(at, roll).unwrap();
            let c = p.world.edit(changes).unwrap();
            p.record_commit(c);
        };
        set(&mut p, at, "snow");
        assert!(p.material_tick(at, 0).is_none());
        set(&mut p, above, "glowstone");
        react(&mut p, 0);
        assert_eq!(p.world.get(at).unwrap(), None);
        put(&mut p, above.0, None);
        set(&mut p, at, "grass_block");
        let side = Block([x + 1, y + 6, z]);
        set(&mut p, side, "dirt");
        react(&mut p, 0);
        assert_eq!(p.block_name(side.0).unwrap().name(), "grass_block");
        set(&mut p, above, "stone");
        react(&mut p, 0);
        assert_eq!(p.block_name(at.0).unwrap().name(), "dirt");
        put(&mut p, above.0, None);
        set(&mut p, at, "redstone_ore");
        p.illuminate(at);
        assert_eq!(p.light.get(at).unwrap().local, 9);
        react(&mut p, 0);
        assert_eq!(p.light.get(at).unwrap().local, 0);
        set(&mut p, at, "copper_block");
        for name in ["exposed_copper", "weathered_copper", "oxidized_copper"] {
            react(&mut p, 0);
            assert_eq!(p.block_name(at.0).unwrap().name(), name);
        }
        set(&mut p, at, "waxed_copper_block");
        assert!(p.material_tick(at, 0).is_none());
        set(&mut p, at, "budding_amethyst");
        for name in [
            "small_amethyst_bud",
            "medium_amethyst_bud",
            "large_amethyst_bud",
            "amethyst_cluster",
        ] {
            react(&mut p, 5);
            assert_eq!(p.block_name(above.0).unwrap().name(), name);
        }
        set(&mut p, at, "mud");
        assert!(p.material_tick(at, 0).is_none());
        set(&mut p, Block([x, y + 5, z]), "stone");
        set(&mut p, Block([x, y + 4, z]), "pointed_dripstone");
        react(&mut p, 0);
        assert_eq!(p.block_name(at.0).unwrap().name(), "clay");
    }
}
