//! Only the host turns a ray into a switch operation. Circuits are local to a dimension.
use super::*;
use craftverse_engine::{
    mod_host::{Approval, PortScript},
    physics::Shape,
    registry::StateRef,
    world::Cell,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
type Pos = [i64; 3];
const MAX_PORTS: usize = 256;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
enum Trigger {
    #[serde(rename = "pulse")]
    Pulse,
    #[serde(rename = "toggle")]
    Toggle,
    #[serde(rename = "rotate")]
    Rotate,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Circuit {
    #[serde(rename = "onUse")]
    triggers: BTreeMap<StableId, Trigger>,
    pub button: StableId,
    pub wire: StableId,
    pub door: StableId,
    pub lamp: StableId,
    pulse: u16,
    pub lever: StableId,
    pub relay: StableId,
    pub inverter: StableId,
    delay: u16,
    pub storage: StableId,
    pub hopper: StableId,
    pub machine: StableId,
    pub interval: u16,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Port {
    pub process: Option<craftverse_engine::processing::Machine>,
    pub cargo: Vec<craftverse_engine::inventory::Slot>,
    pub at: Pos,
    pub id: StableId,
    pub level: u8,
    until: u64,
    pub facing: usize,
    latched: bool,
    pending: Option<(u16, bool)>,
}
impl Port {
    pub fn end(&self, back: bool) -> Pos {
        flow::around(self.at)[[1, 3, 2, 4][(self.facing + if back { 2 } else { 0 }) % 4]]
    }
}
impl Circuit {
    pub(super) fn has_trigger(&self, id: &StableId) -> bool {
        self.triggers.contains_key(id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &StableId> {
        [
            &self.button,
            &self.wire,
            &self.door,
            &self.lamp,
            &self.lever,
            &self.relay,
            &self.inverter,
            &self.storage,
            &self.hopper,
            &self.machine,
        ]
        .into_iter()
    }
    fn accepts(&self, m: &materials::Materials, id: &StableId) -> bool {
        m.gates.contains(id) || self.ids().any(|other| other == id)
    }
    fn logic(&self, id: &StableId) -> bool {
        *id == self.relay || *id == self.inverter
    }
    pub fn thin(&self, id: &StableId) -> bool {
        *id == self.door || *id == self.button || *id == self.wire
    }
    fn panel(&self, m: &materials::Materials, top: bool, open: bool) -> Cell {
        m.resolve(&StateRef {
            id: self.door.clone(),
            properties: BTreeMap::from([
                ("half".into(), if top { "upper" } else { "lower" }.into()),
                ("open".into(), open.to_string()),
            ]),
        })
    }
    fn light(&self, m: &materials::Materials, on: bool) -> Cell {
        m.resolve(&StateRef {
            id: self.lamp.clone(),
            properties: BTreeMap::from([("lit".into(), on.to_string())]),
        })
    }
    pub fn bind(&self, m: &materials::Materials, shapes: &mut Shapes) -> bool {
        if self.triggers.iter().any(|(id, op)| !match op {
            Trigger::Pulse => *id == self.button,
            Trigger::Toggle => *id == self.lever,
            Trigger::Rotate => self.logic(id) || *id == self.machine || *id == self.hopper,
        }) || !(1..=600).contains(&self.interval)
            || !(1..=120).contains(&self.delay)
            || self.ids().collect::<BTreeSet<_>>().len() != self.ids().count()
            || !(1..=600).contains(&self.pulse)
        {
            return false;
        }
        for id in [&self.wire, &self.button] {
            shapes.bind(m.entries[m.initial[id]].voxel.id, Shape::LowerSlab);
        }
        for on in [false, true] {
            for top in [false, true] {
                let Some(v) = self.panel(m, top, on) else {
                    return false;
                };
                shapes.bind(v.id, if on { Shape::Empty } else { Shape::Full });
            }
            if self
                .light(m, on)
                .and_then(|v| v.state)
                .is_none_or(|s| s.brightness.level() != if on { 15 } else { 0 })
            {
                return false;
            }
        }
        self.panel(m, false, false) == Some(m.entries[m.initial[&self.door]].voxel)
    }
}
enum GateInput {
    Hand(f32),
    Power(bool),
}

impl Play {
    fn gate_change(&self, at: Block, input: GateInput) -> Option<Voxel> {
        let v = self.world.get(at).ok()??;
        let entry = &self.materials.entries[v.id.index() as usize];
        let state = &entry.state;
        let open = state.properties["open"] == "true";
        let powered = state.properties["powered"] == "true";
        // A constant input must not undo a manual override. Leave a blocked
        // falling edge unconsumed so it retries on the next simulation step.
        if matches!(input, GateInput::Power(on) if on == powered) {
            return None;
        }
        let mut next = state.clone();
        match input {
            GateInput::Power(on) => {
                next.properties.insert("powered".into(), on.to_string());
                next.properties.insert("open".into(), on.to_string());
            }
            GateInput::Hand(yaw) => {
                next.properties.insert("open".into(), (!open).to_string());
                if !open && state.properties["facing"] == materials::horizontal(yaw, true) {
                    next.properties
                        .insert("facing".into(), materials::horizontal(yaw, false).into());
                }
            }
        }
        let result = self.materials.resolve(&next)?;
        if open && next.properties["open"] == "false" {
            let boxes = self
                .shapes
                .resolve(at, result, true, |b| self.world.get(b).ok().flatten());
            if boxes.bounds(at).any(|area| {
                self.player_intersects(area)
                    || self
                        .sim
                        .cycles
                        .get(&self.instance)
                        .is_some_and(|t| t.mobs.iter().any(|m| m.body().intersects(area)))
            }) {
                return None;
            }
        }
        Some(result)
    }

    pub(super) fn toggle_gate(&mut self, at: Block, yaw: f32) -> bool {
        let Some(next) = self.gate_change(at, GateInput::Hand(yaw)) else {
            return false;
        };
        let Ok(commit) = self.world.edit([(at, Some(next))]) else {
            return false;
        };
        self.record_commit(commit);
        true
    }

    pub fn authorize_port(&mut self, grant: &Approval<'_>) -> bool {
        let Some(c) = &self.game.circuit else {
            return false;
        };
        let Some(package) = self.lock.packages.iter().find(|p| p.id == c.lamp.package()) else {
            return false;
        };
        let Ok(script) = PortScript::authorize(package, grant) else {
            return false;
        };
        self.port_script = Some(script);
        true
    }
    pub(super) fn port_at(&self, at: Block) -> Option<&Port> {
        self.sim
            .cycles
            .get(&self.instance)?
            .ports
            .iter()
            .find(|p| p.at == at.0)
    }
    pub(super) fn ensure_device(&mut self, at: Block, id: &StableId) -> bool {
        if let Some(port) = self.port_at(at) {
            return &port.id == id && self.rules.world_device(id);
        }
        // A generated block may have no instance until it is used.
        if self
            .sim
            .cycles
            .get(&self.instance)
            .is_some_and(|t| t.ports.len() >= MAX_PORTS)
        {
            return false;
        }
        let Ok(Some(voxel)) = self.world.get(at) else {
            return false;
        };
        self.track_port(at, Some(voxel));
        self.port_at(at).is_some_and(|port| &port.id == id)
    }
    pub(super) fn valid_ports(&self, id: &StableId, t: &climate::Cycle) -> bool {
        let mut seen = BTreeSet::new();
        t.ports.len() <= MAX_PORTS
            && t.ports.iter().all(|p| {
                seen.insert(p.at)
                    && self.valid_at(id, p.at)
                    && p.level <= 15
                    && p.facing < 4
                    && if let Some(slots) = self.rules.storage_size(&p.id) {
                        p.cargo.len() == slots
                            && p.cargo
                                .iter()
                                .flatten()
                                .all(|s| self.rules.catalog.valid(s))
                            && p.process.is_none()
                            && p.pending.is_none()
                            && !p.latched
                            && p.until == 0
                            && (p.level == 0
                                || self
                                    .game
                                    .circuit
                                    .as_ref()
                                    .is_some_and(|c| c.storage == p.id))
                    } else if let Some(station) = self.rules.fuel_station(&p.id) {
                        p.cargo.is_empty()
                            && !p.latched
                            && p.pending.is_none()
                            && p.until == 0
                            && (p.level == 0
                                || self
                                    .game
                                    .circuit
                                    .as_ref()
                                    .is_some_and(|c| c.machine == p.id))
                            && p.process.as_ref().is_some_and(|m| {
                                self.rules
                                    .catalog
                                    .processor(station.as_str())
                                    .unwrap()
                                    .valid(m)
                            })
                    } else {
                        self.game.circuit.as_ref().is_some_and(|c| {
                            p.valid_cargo(c, &self.rules)
                                && c.accepts(&self.materials, &p.id)
                                && (!self.materials.gates.contains(&p.id)
                                    || (!p.latched && p.until == 0 && p.facing == 0))
                                && p.pending.is_none_or(|(n, _)| {
                                    c.logic(&p.id) && (1..=c.delay).contains(&n)
                                })
                                && p.until <= t.tick.saturating_add(u64::from(c.pulse))
                        })
                    }
            })
    }
    pub(super) fn companion(&self, action: &Action) -> Option<Option<(Block, Cell)>> {
        let circuit = self.game.circuit.as_ref();
        let (at, v, place) = match *action {
            Action::Place(b, v) => (b, v, true),
            Action::Dig(b) => (b, self.world.get(b).ok()??, false),
        };
        let state = &self.materials.entries[v.id.index() as usize].state;
        let device = self.rules.world_device(&state.id);
        // Merging two slabs can replace the target cell in place. Only
        // digging a bound device reserves space to release existing cargo.
        if self
            .port_at(at)
            .is_some_and(|p| p.id != state.id || ((place || !device) && !p.empty()))
        {
            return None;
        }
        if place && (device || circuit.is_some_and(|c| c.accepts(&self.materials, &state.id))) {
            let needed = 1 + usize::from(circuit.is_some_and(|c| state.id == c.door));
            if self
                .sim
                .cycles
                .get(&self.instance)
                .is_some_and(|t| t.ports.len() + needed > MAX_PORTS)
            {
                return None;
            }
        }
        let Some(c) = circuit else { return Some(None) };
        if state.id != c.door {
            return Some(None);
        }
        let top = state.properties.get("half")? == "upper";
        let b = Block(flow::around(at.0)[if top { 0 } else { 5 }]);
        if place {
            if Some(v) != c.panel(&self.materials, false, false) {
                return None;
            }
            return Some(Some((b, c.panel(&self.materials, true, false))));
        }
        if self.world.get(b).ok()? != c.panel(&self.materials, !top, false) {
            return None;
        }
        Some(Some((b, None)))
    }
    pub(super) fn track_port(&mut self, at: Block, v: Cell) {
        let circuit = self.game.circuit.as_ref();
        let id = v.map(|v| &self.materials.entries[v.id.index() as usize].state.id);
        let storage = id.and_then(|id| self.rules.storage_size(id));
        let station = id.and_then(|id| self.rules.fuel_station(id));
        let id = id.filter(|id| {
            storage.is_some()
                || station.is_some()
                || circuit.is_some_and(|c| c.accepts(&self.materials, id))
        });
        if id.is_none() && !self.sim.cycles.contains_key(&self.instance) {
            return;
        }
        let t = self.sim.cycles.entry(self.instance.clone()).or_default();
        let n = t.ports.len();
        t.ports.retain(|p| p.at != at.0);
        if let Some(id) = id {
            // Port::end counts clockwise from +X. Legacy ports rotate independently.
            let facing = match self
                .rules
                .catalog
                .block_use(id)
                .and_then(|_| v?.state)
                .map(|state| state.facing)
            {
                Some(Facing::South) => 1,
                Some(Facing::West) => 2,
                Some(Facing::North) => 3,
                _ => 0,
            };
            t.ports.push(Port {
                process: station
                    .map(|s| self.rules.catalog.station(s.as_str()).unwrap().create())
                    .or_else(|| {
                        circuit
                            .is_some_and(|c| *id == c.machine)
                            .then(|| self.rules.fresh_machine())
                    }),
                cargo: vec![None; storage.unwrap_or_else(|| circuit.map_or(0, |c| c.capacity(id)))],
                at: at.0,
                id: id.clone(),
                level: 0,
                until: 0,
                facing,
                latched: false,
                pending: None,
            });
        }
        self.sim.dirty |= n != t.ports.len() || id.is_some();
    }
    pub(super) fn press(&mut self, yaw: f32, pitch: f32) -> Option<()> {
        let at = self.pick(yaw, pitch)?.block.0;
        let c = self.game.circuit.as_ref()?;
        let id = self.block_name(at)?.clone();
        if self.rules.catalog.block_use(&id).is_some() {
            return None;
        }
        let t = self.sim.cycles.get_mut(&self.instance)?;
        let p = t.ports.iter_mut().find(|p| p.at == at && p.id == id)?;
        match c.triggers.get(&id)? {
            Trigger::Pulse if p.until <= t.tick => {
                p.until = t.tick.checked_add(u64::from(c.pulse))?
            }
            Trigger::Pulse => return None,
            Trigger::Toggle => p.latched = !p.latched,
            Trigger::Rotate => {
                p.facing = (p.facing + 1) % 4;
                p.pending = None;
                p.latched = false;
            }
        }
        Some(())
    }
    pub(super) fn propagate(&mut self) {
        let Some(c) = &self.game.circuit else { return };
        let t = &self.sim.cycles[&self.instance];
        if t.ports.is_empty() {
            return;
        }
        let mut ports = t.ports.clone();
        let mut index = BTreeMap::new();
        let mut queue = VecDeque::new();
        for (i, p) in ports.iter_mut().enumerate() {
            if !c.accepts(&self.materials, &p.id) || self.block_name(p.at) != Some(&p.id) {
                continue;
            }
            index.insert(p.at, i);
            p.level = 0;
            if let Some((n, value)) = p.pending {
                if n == 1 {
                    p.latched = value;
                    p.pending = None;
                } else {
                    p.pending = Some((n - 1, value));
                }
            }
            if (p.id == c.button && p.until > t.tick)
                || ((c.logic(&p.id) || p.id == c.lever) && p.latched)
            {
                p.level = 15;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let strength = ports[i].level;
            for a in flow::around(ports[i].at) {
                if c.logic(&ports[i].id) && a != ports[i].end(false) {
                    continue;
                }
                let Some(&j) = index.get(&a) else { continue };
                let p = &mut ports[j];
                if p.id == c.button || p.id == c.lever || c.logic(&p.id) {
                    continue;
                }
                let value = strength.saturating_sub(u8::from(p.id == c.wire));
                if value > p.level {
                    p.level = value;
                    if p.id == c.wire {
                        queue.push_back(j);
                    }
                }
            }
        }
        // Sample all inputs before scheduling any edge, including feedback loops.
        for &i in index.values() {
            let p = &ports[i];
            if !c.logic(&p.id) || p.pending.is_some() {
                continue;
            }
            let powered = index.get(&p.end(true)).is_some_and(|&j| {
                let source = &ports[j];
                source.level > 0
                    && (source.id == c.wire
                        || source.id == c.button
                        || source.id == c.lever
                        || (c.logic(&source.id) && source.end(false) == p.at))
            });
            let next = powered ^ (p.id == c.inverter);
            if next != p.latched {
                ports[i].pending = Some((c.delay, next));
            }
        }
        let mut edits = vec![];
        for (&a, &i) in &index {
            let p = &ports[i];
            if self.materials.gates.contains(&p.id) {
                if let Some(next) = self.gate_change(Block(a), GateInput::Power(p.level > 0)) {
                    edits.push((Block(a), Some(next)));
                }
            } else if p.id == c.door {
                let b = flow::around(a)[5];
                let Some(&j) = index.get(&b) else { continue };
                if ports[j].id != c.door {
                    continue;
                }
                let open = ports[i].level.max(ports[j].level) > 0;
                if self.world.get(Block(a)) != Ok(c.panel(&self.materials, false, !open))
                    || self.world.get(Block(b)) != Ok(c.panel(&self.materials, true, !open))
                {
                    continue;
                }
                if !open
                    && [a, b].into_iter().any(|v| {
                        self.actor
                            .body
                            .intersects(Aabb::new(Block(v), [0; 3], [UNIT; 3]).unwrap())
                            || t.mobs.iter().any(|m| m.at == v)
                    })
                {
                    continue;
                }
                edits.push((Block(a), c.panel(&self.materials, false, open)));
                edits.push((Block(b), c.panel(&self.materials, true, open)));
            } else if p.id == c.lamp && p.level != t.ports[i].level {
                let on = if let Some(s) = &self.port_script {
                    let Ok(value) = s.invoke(a, t.tick, p.level) else {
                        return;
                    };
                    value
                } else {
                    p.level > 0
                };
                edits.push((Block(a), c.light(&self.materials, on)));
            }
        }
        if !edits.is_empty() {
            let Ok(commit) = self.world.edit(edits) else {
                return;
            };
            self.record_commit(commit);
        }
        self.sim.cycles.get_mut(&self.instance).unwrap().ports = ports;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow::tests::*;
    fn angles(x: f32, z: f32, dy: f32) -> (f32, f32) {
        (z.atan2(x), (-dy).atan2(x.hypot(z)))
    }
    fn place(p: &mut Play, id: &StableId, x: i64, z: i64) {
        let (yaw, pitch) = angles(x as f32, z as f32, p.game.actor.eye as f32 / 1024.);
        let item = p
            .materials
            .build
            .iter()
            .find(|(_, i)| p.materials.entries[*i].state.id == *id)
            .unwrap()
            .0
            .clone();
        let event = p.request_edit(yaw, pitch, true, item.as_str()).unwrap();
        assert_eq!(p.commit_edit(&event), "ok", "{x} {z} {event}");
    }
    #[test]
    fn device_front_and_transport_direction_survive_reload() {
        let mut p = Play::new(42, true);
        assert!(p.bind_world("local:save:fronts"));
        let [x, floor, z] = p.spawn_point.0;
        let y = floor + 8;
        p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
        let support = p.materials.initial[&p.game.layers.base];
        let circuit = p.game.circuit.as_ref().unwrap();
        let devices = [(circuit.storage.clone(), 1), (circuit.machine.clone(), -1)];
        let mut expected = vec![];
        for (dx, dz, front) in [
            (1, 0, Facing::West),
            (-1, 0, Facing::East),
            (0, 1, Facing::North),
            (0, -1, Facing::South),
        ] {
            for (id, side) in &devices {
                let (u, v) = (2 * dx + side * dz, 2 * dz + side * dx);
                let at = [x + u, y, z + v];
                put(&mut p, [x + u, y - 1, z + v], Some(support));
                place(&mut p, id, u, v);
                expected.push((id, at, front, [x + u - dx, y, z + v - dz]));
            }
        }
        let check = |p: &Play| {
            let ports = &p.sim.cycles[&p.instance].ports;
            assert_eq!(ports.len(), expected.len());
            for &(id, at, front, outlet) in &expected {
                let block = p.world.get(Block(at)).unwrap().unwrap();
                assert_eq!(p.block_name(at), Some(id));
                assert_eq!(block.state.unwrap().facing, front);
                let port = ports.iter().find(|port| port.at == at).unwrap();
                assert_eq!(&port.id, id);
                assert_eq!(port.end(false), outlet);
            }
        };
        check(&p);
        check(&reload(&mut p, Play::new(42, true)));
    }

    #[test]
    fn circuit_trigger_and_block_use_are_mutually_exclusive() {
        use serde_json::{Value, json};
        let mut pack = ecology::tests::selection();
        let file = &mut pack["packages"][0]["files"]["data/workshop.json"];
        let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
        book["blockUses"] = json!([{
            "block": "shoal:block:compactor",
            "kind": "processing",
            "station": "shoal:station:press",
        }]);
        *file = json!(book.to_string());
        assert!(Play::open(42, true, &pack.to_string()).is_none());
        let game = &mut pack["packages"][0]["game"];
        let mut data: Value = serde_json::from_str(game.as_str().unwrap()).unwrap();
        data["circuit"]["onUse"]
            .as_object_mut()
            .unwrap()
            .remove("shoal:block:compactor")
            .unwrap();
        *game = json!(data.to_string());
        let mut p = Play::open(42, true, &pack.to_string()).unwrap();
        assert!(p.bind_world("local:save:fronts"));
        let place = p
            .request_edit(0., -0.48, true, "shoal:item:compactor")
            .unwrap();
        assert_eq!(p.commit_edit(&place), "ok");
        let use_block = r#"{"verb":"use","yaw":0,"pitch":-0.48,"slot":0}"#;
        assert_eq!(p.command(p.epoch(), use_block), "ok");
        let panel: Value = serde_json::from_str(&p.command(p.epoch(), r#""block_panel""#)).unwrap();
        assert_eq!(panel["block"], "shoal:block:compactor");
        assert_eq!(panel["kind"], "processing");
        assert_eq!(p.sim.cycles[&p.instance].ports[0].facing, 0);
    }

    #[test]
    fn button_two_wires_and_door() {
        for make in [other as fn() -> Play, || Play::new(42, true)] {
            let mut p = make();
            while p.stream() {}
            assert!(p.bind_world("local:save:signal"));
            let [x, y, z] = p.actor.body.origin().0.0;
            let g = p.materials.initial[&p.game.layers.top];
            for dx in 1..=4 {
                for dz in -2..=3 {
                    put(&mut p, [x + dx, y - 1, z + dz], Some(g));
                    for h in 0..2 {
                        put(&mut p, [x + dx, y + h, z + dz], None);
                    }
                }
            }
            let c = p.game.circuit.as_ref().unwrap();
            let (button, wire, door, lamp) = (
                c.button.clone(),
                c.wire.clone(),
                c.door.clone(),
                c.lamp.clone(),
            );
            let mut grant = p
                .lock
                .packages
                .iter()
                .find(|v| v.id == lamp.package())
                .unwrap()
                .clone();
            let wasm = wat::parse_str(include_str!(
                "../../../../tests/fixtures/packs/shoal/port.wat"
            ))
            .unwrap();
            let capabilities = &["events", "brightness"];
            assert!(!p.authorize_port(&Approval {
                package: &grant,
                capabilities: &["events"],
                wasm: &wasm
            }));
            if grant.id == "shoal" {
                assert!(p.authorize_port(&Approval {
                    package: &grant,
                    capabilities,
                    wasm: &wasm
                }));
            }
            grant.digest.push('x');
            assert!(!p.authorize_port(&Approval {
                package: &grant,
                capabilities,
                wasm: &wasm
            }));
            place(&mut p, &lamp, 3, 1);
            place(&mut p, &door, 2, 2);
            place(&mut p, &wire, 2, 1);
            place(&mut p, &wire, 2, 0);
            place(&mut p, &button, 2, -1);
            let press = |p: &mut Play| {
                let (yaw, pitch) = angles(2., -1., p.game.actor.eye as f32 / 1024. - 0.1);
                let cmd =
                    serde_json::json!({"verb":"use","slot":0,"yaw":yaw,"pitch":pitch}).to_string();
                let mut forged: serde_json::Value = serde_json::from_str(&cmd).unwrap();
                forged["instance"] = "other:world:elsewhere".into();
                assert_eq!(p.command(p.epoch(), &forged.to_string()), "rejected");
                assert_eq!(p.command(p.epoch(), &cmd), "ok");
                assert_eq!(p.command(p.epoch(), &cmd), "rejected");
                // Even a direct edit cannot place through a rejected pulse.
                let item = p.materials.build[0].0.clone();
                assert!(p.request_edit(yaw, pitch, true, item.as_str()).is_none());
            };
            let check = |p: &Play, open: bool| {
                let c = p.game.circuit.as_ref().unwrap();
                for h in 0..2 {
                    let v = p.world.get(Block([x + 2, y + h, z + 2])).unwrap().unwrap();
                    assert_eq!(Some(v), c.panel(&p.materials, h == 1, open));
                    assert_eq!(p.shapes.shape(v) == Shape::Empty, open);
                }
                assert_eq!(
                    p.world.get(Block([x + 3, y, z + 1])).unwrap(),
                    c.light(&p.materials, open)
                );
            };
            check(&p, false);
            press(&mut p);
            tick(&mut p, 1);
            check(&p, true);
            assert_eq!(
                p.sim.cycles[&p.instance]
                    .ports
                    .iter()
                    .find(|v| v.id == lamp)
                    .unwrap()
                    .level,
                13
            );
            let mut p = reload(&mut p, make());
            assert!(p.bind_world("local:save:signal"));
            let before = p.actor.body;
            let opening = Block([x + 2, y, z + 2]);
            p.actor.body = p.game.actor.body(opening).unwrap();
            tick(&mut p, 90);
            assert_eq!(
                p.shapes.shape(p.world.get(opening).unwrap().unwrap()),
                Shape::Empty
            );
            p.actor.body = before;
            tick(&mut p, 1);
            check(&p, false);
            press(&mut p);
            tick(&mut p, 1);
            check(&p, true);
            let (yaw, pitch) = angles(2., 0., p.game.actor.eye as f32 / 1024. - 0.1);
            let e = p.request_edit(yaw, pitch, false, "").unwrap();
            assert_eq!(p.commit_edit(&e), "ok");
            tick(&mut p, 1);
            check(&p, false);
        }
    }
}

#[cfg(test)]
mod logic_tests {
    use super::*;
    use flow::tests::*;
    fn build(p: &mut Play, at: Pos, id: StableId) {
        let i = p.materials.initial[&id];
        put(p, at, Some(i));
        p.track_port(Block(at), Some(p.voxel(i)));
    }
    #[test]
    fn delayed_feedback_and_callback_rollback() {
        let mut p = other();
        while p.stream() {}
        let [x, y, z] = p.actor.body.origin().0.0;
        let y = y + 8;
        let c = p.game.circuit.as_ref().unwrap();
        let (wire, lever, relay, lamp, inv) = (
            c.wire.clone(),
            c.lever.clone(),
            c.relay.clone(),
            c.lamp.clone(),
            c.inverter.clone(),
        );
        build(&mut p, [x, y, z], lever);
        build(&mut p, [x + 1, y, z], relay);
        build(&mut p, [x + 2, y, z], lamp);
        p.sim.cycles.get_mut(&p.instance).unwrap().ports[0].latched = true;
        tick(&mut p, 4);
        let mut p = reload(&mut p, other());
        tick(&mut p, 2);
        let level = |p: &Play, i: usize| p.sim.cycles[&p.instance].ports[i].level;
        assert_eq!(level(&p, 2), 0);
        let wasm = wat::parse_str(
            include_str!("../../../../tests/fixtures/packs/shoal/port.wat").replace(
                "(call $brightness",
                "(call $brightness (i32.const 15)) unreachable (call $brightness",
            ),
        )
        .unwrap();
        let package = p
            .lock
            .packages
            .iter()
            .find(|p| p.id == "shoal")
            .unwrap()
            .clone();
        assert!(p.authorize_port(&Approval {
            package: &package,
            capabilities: &["events", "brightness"],
            wasm: &wasm
        }));
        tick(&mut p, 1);
        assert_eq!(level(&p, 2), 0);
        assert_eq!(p.sim.cycles[&p.instance].ports[1].pending, Some((1, true)));
        p.port_script = None;
        tick(&mut p, 1);
        assert_eq!(level(&p, 2), 15);
        assert!(p.sim.cycles[&p.instance].ports[1].pending.is_none());
        build(&mut p, [x, y, z + 5], inv);
        for [dx, dz] in [[1, 5], [1, 6], [0, 6], [-1, 6], [-1, 5]] {
            build(&mut p, [x + dx, y, z + dz], wire.clone());
        }
        tick(&mut p, 7);
        assert_eq!(level(&p, 3), 15);
        tick(&mut p, 6);
        assert_eq!(level(&p, 3), 0);
        tick(&mut p, 600);
        assert_eq!(level(&p, 3), 0);
    }
}
