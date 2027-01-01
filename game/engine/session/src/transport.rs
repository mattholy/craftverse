//! One item at a time. A blocked edge never consumes a source stack.
use super::*;
use craftverse_engine::inventory::{Slot, transfer};
use signal::{Circuit, Port};
impl Circuit {
    pub fn capacity(&self, id: &StableId) -> usize {
        if *id == self.storage {
            27
        } else if *id == self.hopper {
            5
        } else {
            0
        }
    }
}
impl Port {
    pub fn empty(&self) -> bool {
        self.process.as_ref().is_none_or(|m| {
            m.output.is_none()
                && m.slots.iter().all(Option::is_none)
                && m.remaining == 0
                && m.recipes_used.is_empty()
        }) && self.cargo.iter().all(Option::is_none)
    }
    pub fn valid_cargo(&self, c: &Circuit, r: &items::Rules) -> bool {
        (self.id == c.machine) == self.process.is_some()
            && self.process.as_ref().is_none_or(|m| r.processor().valid(m))
            && self.cargo.len() == c.capacity(&self.id)
            && self.cargo.iter().flatten().all(|s| r.catalog.valid(s))
    }
    fn insert(&mut self, from: &mut Slot, r: &items::Rules) -> bool {
        self.feed(from, r, None)
    }
    fn feed(&mut self, from: &mut Slot, r: &items::Rules, target: Option<usize>) -> bool {
        let limit = r.catalog.limit(from);
        if let Some(machine) = &mut self.process {
            let station = r.fuel_station(&self.id).unwrap_or(&r.station);
            let proc = r.catalog.processor(station.as_str()).unwrap();
            for i in 0..machine.slots.len() {
                if target.is_some_and(|j| i != j)
                    || (proc.fueled() && !from.as_ref().is_some_and(|s| proc.accepts(i, s)))
                {
                    continue;
                }
                let mut next = machine.clone();
                let mut source = from.clone();
                if transfer(&mut source, &mut next.slots[i], 1, limit, false) {
                    proc.changed(machine, &mut next);
                    if proc.valid(&next) {
                        *machine = next;
                        *from = source;
                        return true;
                    }
                }
            }
            return false;
        }
        self.cargo
            .iter_mut()
            .any(|s| transfer(from, s, 1, limit, false))
    }
    fn extract(&mut self, to: &mut [Slot], r: &items::Rules) -> bool {
        if let Some(m) = &mut self.process {
            let old = m.clone();
            let ok = std::iter::once(&mut m.output).chain(&mut m.slots).any(|s| {
                let limit = r.catalog.limit(s);
                to.iter_mut().any(|dest| transfer(s, dest, 1, limit, false))
            });
            r.processor().changed(&old, m);
            return ok;
        }
        self.cargo.iter_mut().any(|s| {
            let limit = r.catalog.limit(s);
            to.iter_mut().any(|dest| transfer(s, dest, 1, limit, false))
        })
    }
}
fn send(ports: &mut [Port], source: usize, dest: usize, r: &items::Rules) -> bool {
    let Ok([a, b]) = ports.get_disjoint_mut([source, dest]) else {
        return false;
    };
    let front = a.end(false);
    if let Some(machine) = &mut a.process {
        let aligned = if r.fuel_station(&a.id).is_some() {
            flow::around(a.at)[0] == b.at
        } else {
            front == b.at
        };
        if aligned {
            return b.insert(&mut machine.output, r);
        }
        return false;
    }
    let target = if r.fuel_station(&b.id).is_some() {
        Some(usize::from(flow::around(a.at)[0] != b.at))
    } else {
        if b.process.is_some() && b.end(true) != a.at {
            return false;
        }
        None
    };
    a.cargo.iter_mut().any(|slot| b.feed(slot, r, target))
}
impl Play {
    pub(super) fn exchange(
        &mut self,
        yaw: f32,
        pitch: f32,
        slot: usize,
        insert: bool,
    ) -> Option<()> {
        let at = self.pick(yaw, pitch)?.block.0;
        let id = self.block_name(at)?.clone();
        // A bound device requires the host's live access checks, even for one item.
        if self.rules.catalog.block_use(&id).is_some() {
            return None;
        }
        let t = self.sim.cycles.get_mut(&self.instance)?;
        let p = t.ports.iter_mut().find(|p| p.at == at && p.id == id)?;
        let mut bag = self.items.backpack.clone();
        bag.resize(self.rules.capacity, None);
        let changed = if insert {
            p.insert(bag.get_mut(slot)?, &self.rules)
        } else {
            p.extract(&mut bag, &self.rules)
        };
        changed.then_some(())?;
        self.items.backpack = bag;
        Some(())
    }
    pub(super) fn transport(&mut self) -> bool {
        let Some(t) = self.sim.cycles.get(&self.instance) else {
            return false;
        };
        if t.ports.is_empty() {
            return false;
        }
        let index: BTreeMap<_, _> = t
            .ports
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                self.loaded.contains(&Block(p.at).into()) && self.block_name(p.at) == Some(&p.id)
            })
            .map(|(i, p)| (p.at, i))
            .collect();
        // A hopper can address either half, but may move only one item per edge.
        // Resolve both endpoints before mutating any inventories. An unloaded
        // partner must not turn a joined inventory into a partial one.
        let mut routes = BTreeMap::new();
        if self
            .game
            .circuit
            .as_ref()
            .is_some_and(|c| t.tick.is_multiple_of(u64::from(c.interval)))
        {
            for &i in index.values() {
                let port = &t.ports[i];
                if !self.rules.paired(&port.id) {
                    continue;
                }
                let route = self
                    .storage_pair(Block(port.at))
                    .and_then(|pair| match pair {
                        None => Some([Some(i), None]),
                        Some([a, b]) => Some([Some(*index.get(&a.0)?), Some(*index.get(&b.0)?)]),
                    });
                routes.insert(i, route.unwrap_or_default());
            }
        }
        let route = |i| {
            routes
                .get(&i)
                .copied()
                .unwrap_or([Some(i), None])
                .into_iter()
                .flatten()
        };
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        let mut changed = false;
        let mut edits = vec![];
        for &i in index.values() {
            let p = &mut t.ports[i];
            let Some(m) = &mut p.process else { continue };
            let station = self
                .rules
                .fuel_station(&p.id)
                .unwrap_or(&self.rules.station);
            let proc = self.rules.catalog.processor(station.as_str()).unwrap();
            changed |= proc.step(m);
            if proc.fueled() {
                let at = Block(p.at);
                let Ok(Some(voxel)) = self.world.get(at) else {
                    continue;
                };
                let state = &self.materials.entries[voxel.id.index() as usize].state;
                let lit = if m.remaining == 0 { "false" } else { "true" };
                if state.properties.get("lit").is_some_and(|v| v != lit) {
                    let mut next = state.clone();
                    next.properties.insert("lit".into(), lit.into());
                    if let Some(next) = self.materials.resolve(&next) {
                        edits.push((at, Some(next)));
                    }
                }
            }
        }
        if let Some(c) = &self.game.circuit
            && t.tick.is_multiple_of(u64::from(c.interval))
        {
            for &i in index.values() {
                let p = &t.ports[i];
                if p.id != c.hopper || p.level != 0 {
                    continue;
                }
                let around = flow::around(p.at);
                let vertical = |at| {
                    index
                        .get(&at)
                        .copied()
                        .filter(|&j| self.rules.fuel_station(&t.ports[j].id).is_some())
                };
                let output = vertical(around[0]).or_else(|| index.get(&p.end(false)).copied());
                let input = vertical(around[5]).or_else(|| index.get(&p.end(true)).copied());
                if let Some(j) = output
                    && t.ports[j].id != c.hopper
                {
                    changed |= route(j).any(|dest| send(&mut t.ports, i, dest, &self.rules));
                }
                if let Some(j) = input
                    && t.ports[j].id != c.hopper
                {
                    changed |= route(j).any(|src| send(&mut t.ports, src, i, &self.rules));
                }
            }
        }
        if !edits.is_empty()
            && let Ok(commit) = self.world.edit(edits)
        {
            self.record_state_update(commit);
        }
        self.sim.dirty |= changed;
        changed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use flow::tests::*;
    fn device(p: &mut Play, at: [i64; 3], id: &StableId) {
        let i = p.materials.initial[id];
        put(p, at, Some(i));
        p.track_port(Block(at), Some(p.voxel(i)));
    }
    #[test]
    fn bound_devices_reject_direct_exchange_even_with_matching_materials() {
        for item in ["craftverse:item:chest", "craftverse:item:furnace"] {
            let mut p = Play::new(42, true);
            assert!(p.bind_world("local:save:devices"));
            let place = p.request_edit(0., -0.48, true, item).unwrap();
            assert_eq!(p.commit_edit(&place), "ok");
            let port = &mut p.sim.cycles.get_mut(&p.instance).unwrap().ports[0];
            let mut fuel = p.items.backpack[0].clone();
            // Give both directions a valid source and destination.
            assert!(port.insert(&mut fuel, &p.rules));
            let at = port.at;
            assert_eq!(p.pick(0., -0.48).unwrap().block.0, at);
            let before = (p.items(), p.region("simulation"));
            for verb in ["insert", "extract"] {
                let cmd = serde_json::json!({"verb":verb,"slot":0,"yaw":0,"pitch":-0.48});
                assert_eq!(p.command(p.epoch(), &cmd.to_string()), "rejected");
            }
            assert!(p.press(0., -0.48).is_none());
            let open = r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.48}"#;
            assert_eq!(p.command(p.epoch(), open), "ok");
            let view: serde_json::Value =
                serde_json::from_str(&p.command(p.epoch(), r#""block_panel""#)).unwrap();
            let occupied: Vec<_> = view["slots"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| !s.is_null())
                .collect();
            assert_eq!(occupied.len(), 1);
            assert_eq!(
                occupied[0]["item"],
                p.items.backpack[0].as_ref().unwrap().item.as_str()
            );
            assert_eq!(occupied[0]["count"], 1);
            assert_eq!((p.items(), p.region("simulation")), before);
        }
    }

    #[test]
    fn unbound_devices_keep_direct_exchange_and_rotation() {
        let mut p = other();
        assert!(p.bind_world("local:save:ports"));
        let place = p
            .request_edit(0., -0.48, true, "shoal:item:compactor")
            .unwrap();
        assert_eq!(p.commit_edit(&place), "ok");
        let port = |p: &Play| p.sim.cycles[&p.instance].ports[0].facing;
        assert_eq!(port(&p), 0);
        p.items.backpack[0] = Some(p.game.combat.as_ref().unwrap().ammo.clone());
        let before = p.items.backpack[0].clone();
        for verb in ["insert", "use", "extract"] {
            let cmd = serde_json::json!({"verb":verb,"slot":0,"yaw":0,"pitch":-0.48});
            assert_eq!(p.command(p.epoch(), &cmd.to_string()), "ok", "{verb}");
        }
        assert_eq!(port(&p), 1);
        assert_eq!(p.items.backpack[0], before);
        assert!(p.sim.cycles[&p.instance].ports[0].empty());
    }

    #[test]
    fn directed_lines_resume_without_duplicate_cost_or_output() {
        let mut p = other();
        while p.stream() {}
        let [x, y, z] = p.actor.body.origin().0.0;
        let c = p.game.circuit.as_ref().unwrap();
        let (chest, hopper, machine) = (c.storage.clone(), c.hopper.clone(), c.machine.clone());
        for (i, id) in [&chest, &hopper, &machine, &hopper, &chest]
            .into_iter()
            .enumerate()
        {
            device(&mut p, [x + i as i64, y + 6, z], id);
        }
        let feed = ["shoal:item:salt", "shoal:item:salt"];
        let product = "shoal:item:salt_brick";
        let t = p.sim.cycles.get_mut(&p.instance).unwrap();
        for (i, key) in feed.iter().enumerate() {
            t.ports[0].cargo[i] =
                Some(serde_json::from_value(serde_json::json!({"item":key,"count":1})).unwrap());
        }
        t.ports[2].facing = 1;
        tick(&mut p, 48);
        assert!(p.sim.cycles[&p.instance].ports[2].empty());
        p.sim.cycles.get_mut(&p.instance).unwrap().ports[2].facing = 0;
        tick(&mut p, 25);
        assert_eq!(
            p.sim.cycles[&p.instance].ports[2]
                .process
                .as_ref()
                .unwrap()
                .elapsed,
            1
        );
        let mut p = reload(&mut p, other());
        tick(&mut p, 240);
        let t = &p.sim.cycles[&p.instance];
        assert!(t.ports[..4].iter().all(Port::empty));
        let out = &t.ports[4].cargo;
        assert_eq!(out.iter().flatten().count(), 1);
        let stack = out[0].as_ref().unwrap();
        assert_eq!(stack.item.as_str(), product);
        assert_eq!(stack.count.get(), 1);
    }

    #[test]
    fn fueled_hoppers_use_top_side_and_bottom_and_leave_experience_in_the_device() {
        let mut p = Play::new(42, true);
        while p.stream() {}
        let [x, y, z] = p.actor.body.origin().0.0;
        let y = y + 5;
        let c = p.game.circuit.as_ref().unwrap();
        let (hopper, machine, interval) = (c.hopper.clone(), c.machine.clone(), c.interval);
        device(&mut p, [x, y, z], &machine);
        for at in [[x, y + 1, z], [x - 1, y, z], [x, y - 1, z], [x + 1, y, z]] {
            device(&mut p, at, &hopper);
        }
        let stack = |name: &str| {
            serde_json::from_value(
                serde_json::json!({"item":format!("craftverse:item:{name}"),"count":1}),
            )
            .unwrap()
        };
        let t = p.sim.cycles.get_mut(&p.instance).unwrap();
        t.ports[1].cargo[0] = stack("cobblestone");
        t.ports[2].cargo[0] = stack("sand");
        t.ports[2].cargo[1] = stack("oak_planks");
        tick(&mut p, usize::from(interval) + 1);
        let t = &p.sim.cycles[&p.instance];
        assert!(t.ports[1].empty());
        assert_eq!(t.ports[2].cargo[0], stack("sand"));
        assert!(t.ports[2].cargo[1].is_none());
        assert_eq!(t.ports[0].process.as_ref().unwrap().elapsed, 1);
        let mut p = reload(&mut p, Play::new(42, true));
        tick(&mut p, 600 + usize::from(interval));
        let t = &p.sim.cycles[&p.instance];
        assert_eq!(t.ports[3].cargo[0], stack("stone"));
        assert!(t.ports[4].empty());
        let m = t.ports[0].process.as_ref().unwrap();
        assert!(m.output.is_none() && m.slots.iter().all(Option::is_none));
        assert_eq!(m.recipes_used.values().copied().collect::<Vec<_>>(), [1]);
        let records = m.recipes_used.clone();
        let q = reload(&mut p, Play::new(42, true));
        assert_eq!(
            q.sim.cycles[&q.instance].ports[0]
                .process
                .as_ref()
                .unwrap()
                .recipes_used,
            records
        );
    }
    #[test]
    fn full_or_unloaded_edge_keeps_every_item() {
        let mut p = other();
        while p.stream() {}
        let [x, y, z] = p.actor.body.origin().0.0;
        let x = x.div_euclid(16) * 16 + 14;
        let y = y + 5;
        let c = p.game.circuit.as_ref().unwrap();
        let (chest, hopper) = (c.storage.clone(), c.hopper.clone());
        for (i, key) in [&chest, &hopper, &chest].into_iter().enumerate() {
            device(&mut p, [x + i as i64, y, z], key);
        }
        let item = p.game.combat.as_ref().unwrap().ammo.clone();
        let mut block = item.clone();
        block.count = p
            .rules
            .catalog
            .limit(&Some(item.clone()))
            .try_into()
            .unwrap();
        let t = p.sim.cycles.get_mut(&p.instance).unwrap();
        t.ports[0].cargo[0] = Some(item.clone());
        t.ports[2].cargo.fill(Some(block));
        tick(&mut p, 24);
        assert!(p.sim.cycles[&p.instance].ports[0].empty());
        assert_eq!(
            p.sim.cycles[&p.instance].ports[1].cargo[0],
            Some(item.clone())
        );
        assert!(p.companion(&Action::Dig(Block([x + 1, y, z]))).is_none());
        let mut p = reload(&mut p, other());
        p.sim.cycles.get_mut(&p.instance).unwrap().ports[2].cargo[0] = None;
        let pos = ChunkPos::from(Block([x + 2, y, z]));
        p.loaded.remove(&pos);
        tick(&mut p, 24);
        assert!(!p.sim.cycles[&p.instance].ports[1].empty());
        p.loaded.insert(pos);
        tick(&mut p, 24);
        let t = &p.sim.cycles[&p.instance];
        assert!(t.ports[1].empty());
        assert_eq!(t.ports[2].cargo[0], Some(item));
    }
}
