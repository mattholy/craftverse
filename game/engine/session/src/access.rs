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
    #[serde(rename = "table_preview")]
    Preview(StableId),
    #[serde(rename = "table_craft")]
    Craft(StableId),
}

// The host watches only open targets. All viewers of one block lose access
// when it is replaced, even if a new block of the same type occupies the cell.
#[derive(Default)]
pub(super) struct Targets(BTreeMap<(StableId, Block), Arc<()>>);

impl Targets {
    fn watch(&mut self, dimension: &StableId, block: Block) -> Weak<()> {
        self.0.retain(|_, marker| Arc::weak_count(marker) != 0);
        Arc::downgrade(self.0.entry((dimension.clone(), block)).or_default())
    }

    pub(super) fn changed(&mut self, dimension: &StableId, commit: &Commit) {
        if !self.0.is_empty() {
            self.0.retain(|(dim, at), marker| {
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
}

pub(super) fn compatible(c: &signal::Circuit, rules: &items::Rules) -> bool {
    c.ids().all(|id| {
        let Some(binding) = rules.catalog.block_use(id) else {
            return true;
        };
        !c.has_trigger(id)
            && match &binding.kind {
                UseKind::Storage { slots } => id == &c.storage && *slots == c.capacity(id),
                UseKind::Processing { station } => id == &c.machine && station == &rules.station,
                UseKind::Crafting => false,
            }
    })
}

impl Play {
    fn interactive(&self, id: &StableId) -> bool {
        self.rules.catalog.block_use(id).is_some()
            || self
                .game
                .circuit
                .as_ref()
                .is_some_and(|c| c.has_trigger(id))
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
        self.input.panel = None;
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
        let Some(hit) = self.pick(yaw, pitch) else {
            return "rejected";
        };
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
            if self.input.world.is_none() {
                return "rejected";
            }
            let id = id.clone();
            self.input.cancel();
            self.input.panel = Some(Grant {
                instance: self.instance.clone(),
                at: hit.block,
                id,
                yaw,
                pitch,
                marker: self.targets.watch(&self.instance, hit.block),
            });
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
        {
            return None;
        }
        Some(grant)
    }

    // A preview is a disposable plan, not an inventory. Never accept a block,
    // a grid or a precomputed output from a caller. Replan against live stock
    // on every click and publish only the backpack after a complete craft.
    pub(super) fn table_action(&mut self, action: TableAction) -> Option<String> {
        let Some(grant) = self.authorized() else {
            self.input.panel = None;
            return None;
        };
        let table = self.rules.catalog.workbench(&grant.id)?;
        let mut bag = self.items.backpack.clone();
        bag.resize(self.rules.capacity, None);
        let mut grid = Default::default();
        let id = match &action {
            TableAction::Book => {
                return serde_json::to_string(&table.recipe_book(&grid, &bag)).ok();
            }
            TableAction::Preview(id) | TableAction::Craft(id) => id,
        };
        table.place_recipe(id, &mut grid, &mut bag)?;
        if matches!(action, TableAction::Preview(_)) {
            let output = table.preview(&grid)?;
            return Some(serde_json::json!({"slots": grid,"output": output}).to_string());
        }
        if !table.craft(&mut grid, &mut bag) || grid.iter().any(Option::is_some) {
            return None;
        }
        self.items.backpack = bag;
        Some("ok".into())
    }

    fn snapshot(&self) -> Option<String> {
        let grant = self.authorized()?;
        let book = &self.rules.catalog;
        let port = self.sim.cycles.get(&self.instance).and_then(|c| {
            c.ports
                .iter()
                .find(|p| p.at == grant.at.0 && p.id == grant.id)
        });
        let empty = |n| vec![None::<craftverse_engine::inventory::Stack>; n];
        let (kind, slots, output, progress): (_, Vec<Slot>, Slot, _) =
            match &book.block_use(&grant.id)?.kind {
                UseKind::Crafting => ("crafting", empty(9), None, 0),
                UseKind::Storage { slots } => {
                    let cargo = port.map_or_else(|| empty(*slots), |p| p.cargo.clone());
                    if cargo.len() != *slots {
                        return None;
                    }
                    ("storage", cargo, None, 0)
                }
                UseKind::Processing { station } => {
                    let machine = match port {
                        Some(p) => p.process.clone()?,
                        None => book.station(station.as_str())?.create(),
                    };
                    let proc = book.processor(station.as_str())?;
                    let progress = proc.progress(&machine);
                    ("processing", machine.slots, machine.output, progress)
                }
            };
        let mut backpack = self.items.backpack.clone();
        backpack.resize(self.rules.capacity, None);
        Some(
            serde_json::json!({
                "block":grant.id, "kind":kind, "slots":slots, "output":output,
                "progress":progress, "backpack":backpack
            })
            .to_string(),
        )
    }

    pub(super) fn block_panel(&mut self) -> String {
        self.snapshot().unwrap_or_else(|| {
            self.input.panel = None;
            "null".into()
        })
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
}
