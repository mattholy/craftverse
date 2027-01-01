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
        self.process
            .as_ref()
            .is_none_or(|m| m.output.is_none() && m.slots.iter().all(Option::is_none))
            && self.cargo.iter().all(Option::is_none)
    }
    pub fn valid_cargo(&self, c: &Circuit, r: &items::Rules) -> bool {
        (self.id == c.machine) == self.process.is_some()
            && self.process.as_ref().is_none_or(|m| r.processor().valid(m))
            && self.cargo.len() == c.capacity(&self.id)
            && self.cargo.iter().flatten().all(|s| r.catalog.valid(s))
    }
    fn insert(&mut self, from: &mut Slot, r: &items::Rules) -> bool {
        let limit = r.catalog.limit(from);
        if let Some(machine) = &mut self.process {
            let proc = r.processor();
            for i in 0..machine.slots.len() {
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
fn send(ports: &mut [Port], source: usize, dest: usize, r: &items::Rules) {
    let Ok([a, b]) = ports.get_disjoint_mut([source, dest]) else {
        return;
    };
    let aligned = a.end(false) == b.at;
    if let Some(machine) = &mut a.process {
        if aligned {
            b.insert(&mut machine.output, r);
        }
        return;
    }
    if b.process.is_some() && b.end(true) != a.at {
        return;
    }
    for slot in &mut a.cargo {
        if b.insert(slot, r) {
            return;
        }
    }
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
    pub(super) fn transport(&mut self) {
        let Some(c) = &self.game.circuit else { return };
        let t = &self.sim.cycles[&self.instance];
        if t.ports.is_empty() {
            return;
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
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        for &i in index.values() {
            if let Some(m) = &mut t.ports[i].process {
                self.rules.processor().step(m);
            }
        }
        if !t.tick.is_multiple_of(u64::from(c.interval)) {
            return;
        }
        for &i in index.values() {
            let p = &t.ports[i];
            if p.id != c.hopper || p.level != 0 {
                continue;
            }
            let (input, output) = (p.end(true), p.end(false));
            if let Some(&j) = index.get(&output)
                && t.ports[j].id != c.hopper
            {
                send(&mut t.ports, i, j, &self.rules);
            }
            if let Some(&j) = index.get(&input)
                && t.ports[j].id != c.hopper
            {
                send(&mut t.ports, j, i, &self.rules);
            }
        }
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
        for make in [other as fn() -> Play, || Play::new(42, true)] {
            let mut p = make();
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
            let (feed, product) = if chest.as_str() == "shoal:block:crate" {
                (
                    vec!["shoal:item:salt", "shoal:item:salt"],
                    "shoal:item:salt_brick",
                )
            } else {
                (
                    vec!["craftverse:item:dirt", "craftverse:item:spruce_log"],
                    "craftverse:item:bricks",
                )
            };
            let t = p.sim.cycles.get_mut(&p.instance).unwrap();
            for (i, key) in feed.iter().enumerate() {
                t.ports[0].cargo[i] = Some(
                    serde_json::from_value(serde_json::json!({"item":key,"count":1})).unwrap(),
                );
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
            let mut p = reload(&mut p, make());
            tick(&mut p, 240);
            let t = &p.sim.cycles[&p.instance];
            assert!(t.ports[..4].iter().all(Port::empty));
            let out = &t.ports[4].cargo;
            assert_eq!(out.iter().flatten().count(), 1);
            let stack = out[0].as_ref().unwrap();
            assert_eq!(stack.item.as_str(), product);
            assert_eq!(stack.count.get(), 1);
        }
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
