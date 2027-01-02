//! A use request names a direction, never a device or another player's inventory.
use super::*;
use craftverse_engine::{inventory::Slot, workshop::UseKind, world::Commit};
use serde::Deserialize;
use std::sync::{Arc, Weak};

#[derive(Deserialize)]
#[serde(tag = "verb", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Request {
    Use {
        yaw: f32,
        pitch: f32,
        slot: usize,
        held: Option<StableId>,
    },
}

#[derive(Deserialize)]
pub(super) enum TableAction {
    #[serde(rename = "table_book")]
    Book,
    #[serde(rename = "table")]
    Operate(items::TableRequest),
    #[serde(rename = "table_preview")]
    Preview(StableId),
    #[serde(rename = "table_craft")]
    Craft(StableId),
}

// The host watches only open targets. All viewers of one block lose access
// when it is replaced, even if a new block of the same type occupies the cell.
#[derive(Default)]
pub(super) struct Targets {
    markers: BTreeMap<(StableId, Block), Arc<()>>,
    pub(super) revision: u32,
}

impl Targets {
    fn watch(&mut self, dimension: &StableId, block: Block) -> Weak<()> {
        self.markers
            .retain(|_, marker| Arc::weak_count(marker) != 0);
        Arc::downgrade(self.markers.entry((dimension.clone(), block)).or_default())
    }

    pub(super) fn changed(&mut self, dimension: &StableId, commit: &Commit) {
        if !self.markers.is_empty() {
            self.markers.retain(|(dim, at), marker| {
                Arc::weak_count(marker) != 0
                    && (dim != dimension || !commit.changes.contains_key(at))
            });
        }
    }
}

// Stored on the actor's transient input, never in a checkpoint or network patch.
pub(super) struct Grant {
    instance: StableId,
    at: Block,
    id: StableId,
    yaw: f32,
    pitch: f32,
    marker: Weak<()>,
    pair: Option<[Block; 2]>,
    // Issued only to a reader of this live grant. World pickups and gifts
    // can replace its backpack without going through a panel action.
    issued: Option<Issued>,
}

struct Issued {
    revision: u32,
    backpack: Vec<Slot>,
    // Independent viewers and automation share this world inventory.
    cargo: Vec<Slot>,
}

impl Grant {
    fn cells(&self) -> impl Iterator<Item = Block> {
        let [first, second] = self.pair.unwrap_or([self.at, self.at]);
        std::iter::once(first).chain(self.pair.map(|_| second))
    }

    fn storage(&self, ports: &[signal::Port], size: usize) -> Option<(Vec<usize>, Vec<Slot>)> {
        let mut indices = Vec::new();
        let mut cargo = Vec::new();
        for cell in self.cells() {
            let i = ports
                .iter()
                .position(|p| p.at == cell.0 && p.id == self.id && p.cargo.len() == size)?;
            indices.push(i);
            cargo.extend_from_slice(&ports[i].cargo);
        }
        Some((indices, cargo))
    }
}

pub(super) fn compatible(c: &signal::Circuit, rules: &items::Rules) -> bool {
    c.ids().all(|id| {
        let Some(binding) = rules.catalog.block_use(id) else {
            // Direct legacy transfers cannot settle fuel or stored experience.
            return id != &c.machine || !rules.processor().fueled();
        };
        !c.has_trigger(id)
            && match &binding.kind {
                UseKind::Storage { slots, .. } => id == &c.storage && *slots == c.capacity(id),
                UseKind::Processing { station } => id == &c.machine && station == &rules.station,
                UseKind::Crafting => false,
            }
    })
}

impl Play {
    fn interactive(&self, id: &StableId) -> bool {
        self.materials.doors.contains_key(id)
            || self.materials.gates.contains(id)
            || self.rules.catalog.block_use(id).is_some()
            || self
                .game
                .circuit
                .as_ref()
                .is_some_and(|c| c.has_trigger(id))
    }

    fn blocked(&self, at: Block, id: &StableId) -> bool {
        if !matches!(
            self.rules.catalog.block_use(id).map(|b| &b.kind),
            Some(UseKind::Storage {
                requires_clear_top: true,
                ..
            })
        ) {
            return false;
        }
        let above = Block(flow::around(at.0)[5]);
        self.bounds.contains(above)
            && !self
                .world
                .get(above)
                .is_ok_and(|v| v.is_none_or(|v| !v.opaque))
    }

    fn has_item(&self, slot: usize) -> bool {
        self.items.backpack.get(slot).is_some_and(Option::is_some)
            || self
                .items
                .workshop
                .life
                .as_ref()
                .is_some_and(|life| life.offhand.is_some())
    }

    // The edit path enforces the same rule for direct and remote requests.
    pub(super) fn can_build_against(&self, id: &StableId, index: usize) -> bool {
        !self.interactive(id)
            || (self.permit().use_items
                && self.input.secondary
                && (self.creative || self.has_item(index)))
    }

    pub(super) fn use_block(&mut self, request: Request) -> &'static str {
        self.close_panel();
        let Request::Use {
            yaw,
            pitch,
            slot,
            held,
        } = request;
        if !yaw.is_finite()
            || !pitch.is_finite()
            || self.dead()
            || slot >= 9
            || (!self.creative && (slot >= self.rules.capacity || held.is_some()))
            || held
                .as_ref()
                .is_some_and(|id| !self.materials.build.iter().any(|(item, _)| item == id))
        {
            return "rejected";
        }
        let Some(hit) = self.pick_for_use(yaw, pitch, slot) else {
            return "rejected";
        };
        if !self.creative
            && let Some(result) = self.transform_block(hit.block, slot)
        {
            return result;
        }
        let Some(id) = self.block_name(hit.block.0) else {
            return "rejected";
        };
        if !self.interactive(id) {
            return "pass";
        }
        if !self.permit().use_items {
            return "rejected";
        }
        if self.input.secondary
            && (if self.creative {
                held.is_some()
            } else {
                self.has_item(slot)
            })
        {
            return "pass";
        }
        if self.rules.catalog.block_use(id).is_some() {
            if self.input.world.is_none() || !self.items.workshop.table.empty() {
                return "rejected";
            }
            let id = id.clone();
            let Some(pair) = self.storage_pair(hit.block) else {
                return "rejected";
            };
            let cells = pair
                .as_ref()
                .map_or(std::slice::from_ref(&hit.block), |p| p.as_slice());
            if cells.iter().any(|&b| {
                self.blocked(b, &id)
                    || (pair.is_some() && self.port_at(b).is_none_or(|p| p.id != id))
            }) || (pair.is_none()
                && self.rules.world_device(&id)
                && !self.ensure_device(hit.block, &id))
            {
                return "rejected";
            }
            self.input.cancel();
            self.input.panel = Some(Grant {
                instance: self.instance.clone(),
                at: hit.block,
                id,
                yaw,
                pitch,
                issued: None,
                pair,
                marker: self.targets.watch(&self.instance, hit.block),
            });
        } else if self.materials.doors.contains_key(id) {
            if !self.toggle_door(hit.block) {
                return "rejected";
            }
            self.input.cancel();
        } else if self.materials.gates.contains(id) {
            if !self.toggle_gate(hit.block, yaw) {
                return "rejected";
            }
            self.input.cancel();
        } else if self.press(yaw, pitch).is_some() {
            self.input.cancel();
            self.sim.dirty = true;
        } else {
            return "rejected";
        }
        "ok"
    }

    fn authorized(&self) -> Option<&Grant> {
        let grant = self.input.panel.as_ref()?;
        if self.dead()
            || !self.permit().use_items
            || self.observing()
            || grant.instance != self.instance
            || grant.marker.upgrade().is_none()
            || !self.loaded.contains(&grant.at.into())
            || self.pick(grant.yaw, grant.pitch)?.block != grant.at
            || self.block_name(grant.at.0)? != &grant.id
            || self.storage_pair(grant.at)? != grant.pair
            || grant.cells().any(|b| self.blocked(b, &grant.id))
        {
            return None;
        }
        Some(grant)
    }

    pub(super) fn maintain_table(&mut self) -> bool {
        if self.input.panel.is_some() {
            if self.authorized().is_some() {
                return false;
            }
            self.input.panel = None;
        }
        !self.items.workshop.table.empty() && self.return_table()
    }

    // A network peer can keep sending camera input even while its UI is open.
    // Recheck immediately, so looking back cannot revive an abandoned grant.
    pub(super) fn follow_panel_aim(&mut self, yaw: f32, pitch: f32) {
        if let Some(grant) = &mut self.input.panel {
            grant.yaw = yaw;
            grant.pitch = pitch;
            self.maintain_table();
        }
    }

    // Deterministic rounding for the fractional part of stored experience.
    pub(super) fn experience_roll(&self, at: Block) -> impl FnMut() -> u8 + use<> {
        let tick = self.sim.cycles.get(&self.instance).map_or(0, |t| t.tick);
        let [x, y, z] = at.0;
        let seed = self
            .generator
            .draw(u64::from_be_bytes(*b"deviceXP") ^ y as u64, x, z);
        let mut stream =
            craftverse_engine::random::WorldSeed(seed).entity(tick ^ (u64::from(self.clock) << 32));
        move || (stream.next_u64() % 100) as u8
    }

    pub(super) fn table_action(&mut self, action: TableAction) -> Option<String> {
        let Some(grant) = self.authorized() else {
            self.close_panel();
            return None;
        };
        if let TableAction::Operate(request) = action {
            let issued = grant.issued.as_ref()?;
            if issued.revision != request.revision
                || issued.backpack != self.items.backpack
                || self.creative
            {
                return None;
            }
            if self.rules.world_device(&grant.id) {
                let at = grant.at.0;
                let id = &grant.id;
                let ports = &self.sim.cycles.get(&self.instance)?.ports;
                let next = if let Some(station) = self.rules.fuel_station(id) {
                    let index = ports.iter().position(|p| p.at == at && &p.id == id)?;
                    let machine = ports[index].process.as_ref()?;
                    if !machine
                        .slots
                        .iter()
                        .chain([&machine.output])
                        .eq(&issued.cargo)
                    {
                        return None;
                    }
                    let proc = self.rules.catalog.processor(station.as_str())?;
                    let (next, m) = self.items.at_machine(
                        &self.rules,
                        proc,
                        machine,
                        request,
                        self.experience_roll(grant.at),
                    )?;
                    self.sim.cycles.get_mut(&self.instance)?.ports[index].process = Some(m);
                    next
                } else {
                    let size = self.rules.storage_size(id)?;
                    let (indices, current) = grant.storage(ports, size)?;
                    if current != issued.cargo {
                        return None;
                    }
                    let (next, cargo) = self.items.at_storage(&self.rules, &current, request)?;
                    let ports = &mut self.sim.cycles.get_mut(&self.instance)?.ports;
                    for (i, half) in indices.into_iter().zip(cargo.chunks_exact(size)) {
                        ports[i].cargo.clone_from_slice(half);
                    }
                    next
                };
                self.sim.dirty = true;
                self.items = next;
            } else {
                let table = self.rules.catalog.workbench(&grant.id)?;
                self.items = self.items.at_table(&self.rules, &table, request)?;
            }
            self.input.panel.as_mut()?.issued = None;
            return Some("ok".into());
        }
        let personal = &self.items.workshop.table;
        let id = match &action {
            TableAction::Book => return serde_json::to_string(&self.panel_recipes()?).ok(),
            TableAction::Preview(id) | TableAction::Craft(id) if personal.empty() => id,
            _ => return None,
        };
        let table = self.rules.catalog.workbench(&grant.id)?;
        let mut bag = self.items.backpack.clone();
        bag.resize(self.rules.capacity, None);
        let mut grid = personal.slots.clone();
        table.place_recipe(id, &mut grid, &mut bag)?;
        if matches!(action, TableAction::Preview(_)) {
            let output = table.preview(&grid)?;
            return Some(serde_json::json!({"slots": grid,"output": output}).to_string());
        }
        if !table.craft(&mut grid, &mut bag) || grid.iter().any(Option::is_some) {
            return None;
        }
        self.input.panel.as_mut()?.issued = None;
        self.items.backpack = bag;
        Some("ok".into())
    }

    pub(super) fn panel_recipes(&self) -> Option<Vec<craftverse_engine::crafting::BookEntry<'_>>> {
        let table = self.rules.catalog.workbench(&self.authorized()?.id)?;
        let mut bag = self.items.backpack.clone();
        bag.resize(self.rules.capacity, None);
        Some(table.recipe_book(&self.items.workshop.table.slots, &bag))
    }

    fn snapshot(&mut self) -> Option<serde_json::Value> {
        self.authorized()?;
        let grant = self.input.panel.as_mut()?;
        let personal = &self.items.workshop.table;
        let book = &self.rules.catalog;
        let ports = self
            .sim
            .cycles
            .get(&self.instance)
            .map(|c| c.ports.as_slice());
        let mut fuel = None;
        let (kind, slots, output, progress): (_, Vec<Slot>, Slot, _) =
            match &book.block_use(&grant.id)?.kind {
                UseKind::Crafting => {
                    let output = book.workbench(&grant.id)?.preview(&personal.slots).cloned();
                    ("crafting", personal.slots.to_vec(), output, 0)
                }
                UseKind::Storage { slots, .. } => {
                    let (_, cargo) = grant.storage(ports?, *slots)?;
                    ("storage", cargo, None, 0)
                }
                UseKind::Processing { station } => {
                    let port = ports
                        .and_then(|p| p.iter().find(|p| p.at == grant.at.0 && p.id == grant.id));
                    let machine = match port {
                        Some(p) => p.process.clone()?,
                        None => book.station(station.as_str())?.create(),
                    };
                    let proc = book.processor(station.as_str())?;
                    if proc.fueled() {
                        port?;
                        fuel = Some(
                            (u32::from(machine.remaining) * 100)
                                .div_ceil(u32::from(machine.duration).max(1)),
                        );
                    }
                    let progress = proc.progress(&machine);
                    ("processing", machine.slots, machine.output, progress)
                }
            };
        if !self.creative && (kind == "crafting" || kind == "storage" || fuel.is_some()) {
            let mut cargo = if kind == "crafting" {
                vec![]
            } else {
                slots.clone()
            };
            if fuel.is_some() {
                cargo.push(output.clone());
            }
            if grant.issued.as_ref().is_none_or(|issued| {
                issued.backpack != self.items.backpack || issued.cargo != cargo
            }) {
                self.targets.revision = self.targets.revision.checked_add(1)?;
                grant.issued = Some(Issued {
                    revision: self.targets.revision,
                    backpack: self.items.backpack.clone(),
                    cargo,
                });
            }
        }
        let mut backpack = self.items.backpack.clone();
        backpack.resize(self.rules.capacity, None);
        Some(serde_json::json!({
                "block":grant.id, "kind":kind, "slots":slots, "output":output,
                "progress":progress, "fuel":fuel, "backpack":backpack,
                "revision":grant.issued.as_ref().map(|issued| issued.revision),
                "cursor":personal.cursor,"cursorLimit":book.limit(&personal.cursor)
        }))
    }

    pub(super) fn panel_view(&mut self) -> serde_json::Value {
        self.snapshot().unwrap_or_else(|| {
            self.close_panel();
            serde_json::Value::Null
        })
    }

    pub(super) fn block_panel(&mut self) -> String {
        self.panel_view().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn setup() -> Play {
        let mut p = Play::new(42, false);
        assert!(p.bind_world("local:save:access"));
        p.items.backpack = serde_json::from_value(json!([
            {"item":"craftverse:item:crafting_table","count":1},
            {"item":"craftverse:item:chest","count":2}
        ]))
        .unwrap();
        assert_eq!(use_slot(&mut p, 0), "pass");
        let place = p.request_edit(0., -0.48, true, "0").unwrap();
        assert_eq!(p.commit_edit(&place), "ok");
        p.step(0., 0., 0., false, false, false);
        assert!(p.items.backpack[0].is_none());
        p
    }

    fn use_slot(p: &mut Play, slot: usize) -> String {
        p.command(
            p.epoch(),
            &json!({"verb":"use","yaw":0,"pitch":-0.48,"slot":slot}).to_string(),
        )
    }

    fn view(p: &mut Play) -> Value {
        serde_json::from_str(&p.command(p.epoch(), r#""block_panel""#)).unwrap()
    }

    #[test]
    fn empty_and_held_use_but_only_held_secondary_places() {
        let mut p = setup();
        let before = p.items.backpack.clone();
        for slot in [0, 1] {
            assert_eq!(use_slot(&mut p, slot), "ok");
            assert_eq!(view(&mut p)["kind"], "crafting");
            assert!(p.request_edit(0., -0.48, true, "1").is_none());
            assert!(view(&mut p).is_null());
        }
        p.step(0., 0., 0., false, true, false);
        assert_eq!(use_slot(&mut p, 0), "ok");
        assert_eq!(view(&mut p)["kind"], "crafting");
        assert_eq!(use_slot(&mut p, 1), "pass");
        assert!(view(&mut p).is_null());
        let place = p.request_edit(0., -0.48, true, "1").unwrap();
        p.set_permissions(Permissions {
            use_items: false,
            ..Permissions::LOCAL
        });
        assert_eq!(p.commit_edit(&place), "stale");
        assert_eq!(use_slot(&mut p, 1), "rejected");
        assert!(p.request_edit(0., -0.48, true, "1").is_none());
        assert_eq!(p.items.backpack, before);
        p.set_permissions(Permissions::LOCAL);
        assert_eq!(use_slot(&mut p, 9), "rejected");
        assert_eq!(
            p.command(
                p.epoch(),
                r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.48,"held":"craftverse:item:chest"}"#
            ),
            "rejected"
        );
        assert_eq!(use_slot(&mut p, 1), "pass");
        let place = p.request_edit(0., -0.48, true, "1").unwrap();
        assert_eq!(p.commit_edit(&place), "ok");
        assert_eq!(p.commit_edit(&place), "stale");
        assert_eq!(p.items.backpack[1].as_ref().unwrap().count.get(), 1);
        assert_eq!(use_slot(&mut p, 0), "ok");
        assert_eq!(view(&mut p)["kind"], "storage");
    }

    #[test]
    fn closing_losing_reach_and_replacing_the_same_block_revoke_access() {
        let mut p = setup();
        assert_eq!(use_slot(&mut p, 0), "ok");
        assert_eq!(p.command(p.epoch(), r#""cancel""#), "ok");
        assert!(view(&mut p).is_null());
        assert_eq!(use_slot(&mut p, 0), "ok");
        let original = p.actor.body;
        let [x, y, z] = p.spawn_point.0;
        p.actor.body = p.game.actor.body(Block([x, y + 15, z])).unwrap();
        assert!(view(&mut p).is_null());
        p.actor.body = original;
        assert!(view(&mut p).is_null());
        assert_eq!(use_slot(&mut p, 0), "ok");
        let at = p.input.panel.as_ref().unwrap().at;
        let index = p.world.get(at).unwrap().unwrap().id.index() as usize;
        flow::tests::put(&mut p, at.0, None);
        flow::tests::put(&mut p, at.0, Some(index));
        assert!(view(&mut p).is_null());
        assert_eq!(use_slot(&mut p, 0), "ok");
        assert_eq!(view(&mut p)["kind"], "crafting");
    }

    fn operation(p: &mut Play, revision: &Value, action: Value) -> String {
        let cmd = json!({"table":{"revision":revision,"action":action}});
        p.command(p.epoch(), &cmd.to_string())
    }

    fn stack(name: &str, count: u16) -> Slot {
        serde_json::from_value(json!({"item":format!("craftverse:item:{name}"),"count":count}))
            .unwrap()
    }

    #[test]
    fn same_hotbar_key_preserves_the_stack_in_both_inventories() {
        let mut p = setup();
        let same = json!({"hotbar":{"from":["backpack",1],"index":1}});
        assert!(p.inventory_action(&same.to_string()));
        assert_eq!(p.items.backpack[1], stack("chest", 2));
        assert_eq!(use_slot(&mut p, 1), "ok");
        let revision = view(&mut p);
        assert_eq!(operation(&mut p, &revision["revision"], same), "ok");
        assert_eq!(p.items.backpack[1], stack("chest", 2));
        let current = view(&mut p);
        let swap = json!({"hotbar":{"from":["backpack",1],"index":0}});
        assert_eq!(operation(&mut p, &current["revision"], swap), "ok");
        assert_eq!(p.items.backpack[0], stack("chest", 2));
        assert!(p.items.backpack[1].is_none());
    }

    #[test]
    fn stale_or_out_of_scope_gestures_never_touch_live_inventory() {
        let mut p = setup();
        p.items.backpack[0] = stack("spruce_planks", 5);
        assert_eq!(use_slot(&mut p, 0), "ok");
        let take = json!({"click":{"slot":["backpack",0],"right":true}});
        let first = view(&mut p);
        // An asynchronous pickup after the screen was rendered.
        p.items.backpack[1] = stack("spruce_planks", 1);
        assert_eq!(
            operation(&mut p, &first["revision"], take.clone()),
            "rejected"
        );
        let current = view(&mut p);
        assert_ne!(current["revision"], first["revision"]);
        assert_eq!(operation(&mut p, &current["revision"], take.clone()), "ok");
        assert_eq!(operation(&mut p, &current["revision"], take), "rejected");
        let held = view(&mut p);
        assert_eq!(held["cursor"]["count"], 3);
        assert_eq!(held["backpack"][0]["count"], 2);
        let before = p.items();
        for bad in [
            json!({"click":{"slot":["grid",9],"right":false}}),
            json!({"hotbar":{"from":["grid",1],"index":9}}),
            json!({"quick":["chest",0]}),
            json!({"spread":{"slots":[["grid",1],["grid",2],["grid",3],["kiln",0]],"right":true}}),
            json!({"spread":{"slots":[["grid",1]],"right":true,"fill":true}}),
            json!({"click":{"slot":["grid",0],"right":true,"count":64}}),
            json!({"palette":"craftverse:item:stone"}),
            json!("craft_all"),
        ] {
            assert_eq!(operation(&mut p, &held["revision"], bad), "rejected");
            assert_eq!(p.items(), before);
        }
        let drag = json!({"spread":{"slots":[["grid",2],["grid",2],["grid",5]],"right":false}});
        assert_eq!(operation(&mut p, &held["revision"], drag), "ok");
        let laid = view(&mut p);
        assert_eq!(laid["cursor"]["count"], 1);
        assert_eq!(laid["output"]["count"], 4);
        // Incompatible sticks do not overwrite the planks on the cursor.
        assert_eq!(
            operation(&mut p, &laid["revision"], json!("craft")),
            "rejected"
        );
        assert_eq!(view(&mut p), laid);
        assert_eq!(operation(&mut p, &laid["revision"], json!("gather")), "ok");
        let gathered = view(&mut p);
        assert_eq!(gathered["cursor"]["count"], 6);
        assert!(gathered["output"].is_null());
    }

    #[test]
    fn batch_is_limited_by_output_space_and_a_partial_cursor_cannot_split_a_product() {
        let mut p = setup();
        p.items.backpack = vec![stack("stone", 64); p.rules.capacity];
        p.items.backpack[0] = stack("spruce_log", 5);
        p.items.backpack[1] = stack("spruce_planks", 54);
        assert_eq!(use_slot(&mut p, 0), "ok");
        let move_log = json!({"hotbar":{"from":["grid",8],"index":0}});
        let open = view(&mut p);
        assert_eq!(operation(&mut p, &open["revision"], move_log), "ok");
        p.items.backpack[0] = stack("stone", 64);
        let laid = view(&mut p);
        assert_eq!(
            operation(&mut p, &laid["revision"], json!("craft_all")),
            "ok"
        );
        let partial = view(&mut p);
        assert_eq!(partial["slots"][8]["count"], 3);
        assert_eq!(partial["backpack"][1]["count"], 62);
        assert_eq!(
            operation(&mut p, &partial["revision"], json!("craft_all")),
            "rejected"
        );
        let take = json!({"click":{"slot":["backpack",1],"right":false}});
        assert_eq!(operation(&mut p, &partial["revision"], take), "ok");
        let held = view(&mut p);
        assert_eq!(
            operation(&mut p, &held["revision"], json!("craft")),
            "rejected"
        );
        assert_eq!(view(&mut p), held);
    }

    #[test]
    fn a_full_world_preserves_unreturned_stacks_across_save_then_retries_once() {
        let mut p = setup();
        p.items.backpack = vec![stack("stone", 64); p.rules.capacity];
        p.items.backpack[0] = stack("spruce_log", 5);
        assert_eq!(use_slot(&mut p, 0), "ok");
        let open = view(&mut p);
        assert_eq!(
            operation(
                &mut p,
                &open["revision"],
                json!({"click":{"slot":["backpack",0],"right":false}})
            ),
            "ok"
        );
        let held = view(&mut p);
        assert_eq!(
            operation(
                &mut p,
                &held["revision"],
                json!({"click":{"slot":["grid",8],"right":true}})
            ),
            "ok"
        );
        p.items.backpack[0] = stack("stone", 64);
        let mut full = vec![stack("stone", 1); 255];
        assert!(
            p.sim
                .return_drops(&p.instance, p.actor.body.origin().0, full.iter_mut(), true)
        );
        for _ in 0..2 {
            assert_eq!(p.command(p.epoch(), r#""cancel""#), "ok");
        }
        assert!(p.items.workshop.table.cursor.is_none());
        assert_eq!(p.items.workshop.table.slots[8], stack("spruce_log", 1));
        assert_eq!(use_slot(&mut p, 0), "rejected");
        assert_eq!(p.sim.drops[&p.instance].len(), 256);
        assert_eq!(
            Some(p.sim.drops[&p.instance].last().unwrap().stack.clone()),
            stack("spruce_log", 4)
        );
        let mut q = Play::new(42, false);
        for key in p.take_regions() {
            assert!(q.restore_region(&key, &p.region(&key).unwrap()));
        }
        assert!(q.restore_items(&p.items()));
        assert!(q.restore_player(&p.player()));
        assert!(q.bind_world("local:save:access"));
        assert_eq!(p.items(), q.items());
        assert!(view(&mut q).is_null());
        q.sim.drops.get_mut(&q.instance).unwrap().remove(0);
        q.step(0., 0., 0., false, false, false);
        assert!(q.items.workshop.table.empty());
        assert_eq!(q.command(q.epoch(), r#""cancel""#), "ok");
        let logs: Vec<_> = q.sim.drops[&q.instance]
            .iter()
            .filter(|d| d.stack.item.as_str() == "craftverse:item:spruce_log")
            .map(|d| d.stack.count.get())
            .collect();
        assert_eq!(logs, [4, 1]);
        assert!(q.valid_drops(&q.sim));
        assert!(q.take_regions().iter().any(|name| name == "simulation"));
    }
}
