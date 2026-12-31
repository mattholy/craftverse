//! Personal inventory is checkpointed with the player. UI selection never owns a stack.
use super::*;
use craftverse_engine::{
    inventory::{Slot, Stack, deposit, transfer},
    processing::{Machine, Processor},
    workshop::Workshop as Catalog,
};
use serde::{Deserialize, Serialize};

pub(super) struct Rules {
    pub life: Option<craftverse_engine::workshop::vitals::Life>,
    pub(super) catalog: Catalog,
    station: StableId,
    pub(super) capacity: usize,
}
impl Rules {
    pub(super) fn open(catalog: Catalog, id: &str, creative: bool) -> Option<(Self, Items)> {
        let start = catalog.start(id)?;
        let station = start.station.clone();
        let capacity = usize::from(start.capacity.get());
        let initial = if creative {
            &start.items
        } else {
            start.survival_items.as_ref().unwrap_or(&start.items)
        };
        let mut items = Items {
            backpack: initial.iter().cloned().map(Some).collect(),
            workshop: Workshop {
                kiln: catalog.station(station.as_str())?.create(),
                ..Default::default()
            },
        };
        let life = if creative { None } else { start.life.clone() };
        let rules = Self {
            catalog,
            station,
            capacity,
            life,
        };
        items.workshop.life = life::State::new(&rules);
        Some((rules, items))
    }
    pub(super) fn fresh_machine(&self) -> Machine {
        self.catalog
            .station(self.station.as_str())
            .unwrap()
            .create()
    }
    pub(super) fn processor(&self) -> Processor<'_> {
        self.catalog.processor(self.station.as_str()).unwrap()
    }
}

// Only saves predating processing lack the legacy two-slot field.
fn legacy_machine() -> Machine {
    Machine {
        slots: vec![None, None],
        output: None,
        elapsed: 0,
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Drop {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instance: Option<StableId>,
    position: [i64; 3],
    stack: Stack,
}
impl Drop {
    fn nearby(&self, feet: [i64; 3], instance: Option<&StableId>) -> bool {
        self.instance.as_ref() == instance
            && self
                .position
                .iter()
                .zip(feet)
                .all(|(a, b)| a.abs_diff(b) <= 2)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Workshop {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<life::State>,
    chest: [Slot; 12],
    grid: [Slot; 4],
    ground: Vec<Drop>,
    #[serde(default = "legacy_machine")]
    pub(super) kiln: Machine,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Items {
    pub(super) backpack: Vec<Slot>,
    #[serde(default)]
    pub(super) workshop: Workshop,
}
impl Default for Workshop {
    fn default() -> Self {
        Self {
            life: None,
            chest: Default::default(),
            grid: Default::default(),
            ground: vec![],
            kiln: legacy_machine(),
        }
    }
}

#[derive(Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Group {
    Backpack,
    Chest,
    Grid,
    Kiln,
}
type Address = (Group, usize);

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Move {
        from: Address,
        to: Address,
        one: bool,
    },
    Equip(usize),
    Unequip,
    Dispel(StableId),
    Eat(usize),
    Quick(Address),
    Drop(Address),
    Pickup(usize),
    Craft,
    Collect,
}

impl Items {
    pub(super) fn revive(
        &mut self,
        r: &Rules,
        position: [i64; 3],
        instance: Option<&StableId>,
    ) -> Option<()> {
        let rule = &r.life.as_ref()?.respawn;
        let mut next = life::State::new(r)?;
        let old = self.workshop.life.as_mut()?;
        next.claimed = old.claimed;
        if rule.keep_xp {
            next.xp = old.xp
        }
        if !rule.keep_items {
            for slot in self
                .backpack
                .iter_mut()
                .chain(std::iter::once(&mut old.gear))
            {
                if self.workshop.ground.len() == 256 {
                    break;
                }
                if let Some(stack) = slot.take() {
                    self.workshop.ground.push(Drop {
                        instance: instance.cloned(),
                        position,
                        stack,
                    });
                }
            }
        }
        next.gear = old.gear.take();
        self.workshop.life = Some(next);
        Some(())
    }

    fn valid(&self, rules: &Rules) -> bool {
        match (&self.workshop.life, &rules.life) {
            (Some(state), Some(spec)) if state.valid(rules, spec) => (),
            (None, None) => (),
            _ => return false,
        }
        rules.processor().valid(&self.workshop.kiln)
            && self.backpack.len() <= rules.capacity
            && self.workshop.ground.len() <= 256
            && self.workshop.ground.iter().all(|d| {
                d.position.iter().all(|n| n.unsigned_abs() < 1 << 30)
                    && rules.catalog.valid(&d.stack)
            })
            && self
                .backpack
                .iter()
                .chain(&self.workshop.chest)
                .chain(&self.workshop.grid)
                .flatten()
                .all(|s| rules.catalog.valid(s))
    }
    fn slot(&mut self, (group, i): Address) -> Option<&mut Slot> {
        match group {
            Group::Backpack => self.backpack.get_mut(i),
            Group::Chest => self.workshop.chest.get_mut(i),
            Group::Kiln => self.workshop.kiln.slots.get_mut(i),
            Group::Grid => self.workshop.grid.get_mut(i),
        }
    }

    // Mutate only the candidate. Invalid addresses, a failed exchange or a
    // partial craft output discard the entire candidate before publication.
    fn apply(
        &mut self,
        action: Action,
        feet: [i64; 3],
        instance: Option<&StableId>,
        rules: &Rules,
    ) -> Option<()> {
        let old = self.workshop.kiln.clone();
        let book = &rules.catalog;
        match action {
            Action::Equip(i) => self
                .workshop
                .life
                .as_mut()?
                .equip(rules, self.backpack.get_mut(i)?)?,
            Action::Unequip => self
                .workshop
                .life
                .as_mut()?
                .unequip(rules, &mut self.backpack)?,
            Action::Dispel(id) => self.workshop.life.as_mut()?.dispel(rules, &id)?,
            Action::Eat(i) => self
                .workshop
                .life
                .as_mut()?
                .eat(rules, self.backpack.get_mut(i)?)?,
            Action::Collect => {
                let limit = book.limit(&self.workshop.kiln.output);
                deposit(&mut self.workshop.kiln.output, &mut self.backpack, limit).then_some(())?;
            }
            Action::Craft => {
                book.craft(&mut self.workshop.grid, &mut self.backpack)
                    .then_some(())?;
            }
            Action::Move { from, to, one } => {
                if from == to {
                    return None;
                }
                let mut source = self.slot(from)?.take();
                let dest = self.slot(to)?;
                let limit = book.limit(&source);
                // Swaps can involve two different stack limits. Both are revalidated below.
                let limit = if matches!((&source,&*dest),(Some(a),Some(b)) if !a.matches(b)) {
                    limit.max(book.limit(dest))
                } else {
                    limit
                };
                transfer(
                    &mut source,
                    dest,
                    if one { 1 } else { u16::MAX },
                    limit,
                    !one,
                )
                .then_some(())?;
                *self.slot(from)? = source;
            }
            Action::Quick(from) => {
                let mut source = self.slot(from)?.take();
                let target: &mut [Slot] = if from.0 == Group::Backpack {
                    &mut self.workshop.chest
                } else {
                    &mut self.backpack
                };
                let limit = book.limit(&source);
                deposit(&mut source, target, limit).then_some(())?;
                *self.slot(from)? = source;
            }
            Action::Drop(from) => {
                if self.workshop.ground.len() >= 256 {
                    return None;
                }
                let stack = self.slot(from)?.take()?;
                self.workshop.ground.push(Drop {
                    instance: instance.cloned(),
                    position: feet,
                    stack,
                });
            }
            Action::Pickup(i) => {
                let d = self.workshop.ground.get(i)?;
                if !d.nearby(feet, instance) {
                    return None;
                }
                let mut stack = Some(d.stack.clone());
                let limit = book.limit(&stack);
                deposit(&mut stack, &mut self.backpack, limit).then_some(())?;
                if let Some(left) = stack {
                    self.workshop.ground[i].stack = left
                } else {
                    self.workshop.ground.remove(i);
                }
            }
        }
        rules.processor().changed(&old, &mut self.workshop.kiln);
        self.valid(rules).then_some(())
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn restore_items(&mut self, json: &str) -> bool {
        let Ok(items) = serde_json::from_str::<Items>(json) else {
            return false;
        };
        if !items.valid(&self.rules)
            || items.workshop.ground.iter().any(|d| {
                d.instance
                    .as_ref()
                    .is_some_and(|id| *id == self.start_id || !self.game.travel.contains(id))
            })
        {
            return false;
        }
        self.input.cancel();
        self.items = items;
        true
    }
    pub fn items(&self) -> String {
        serde_json::to_string(&self.items).unwrap()
    }
    pub fn kiln_progress(&self) -> u32 {
        self.rules.processor().progress(&self.items.workshop.kiln)
    }
    pub fn inventory_view(&self) -> String {
        let feet = self.actor.body.origin().0.0;
        let mut view = self.items.clone();
        view.backpack
            .resize(view.backpack.len().max(self.rules.capacity), None);
        let nearby = view
            .workshop
            .ground
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                d.nearby(
                    feet,
                    (self.instance != self.start_id).then_some(&self.instance),
                )
                .then_some(i)
            })
            .collect::<Vec<_>>();
        let output = self.rules.catalog.preview(&view.workshop.grid);
        serde_json::json!({
            "growth":self.rules.life.as_ref().and_then(|l|l.growth.as_ref()).map(|g|g.threshold),
            "vitals":view.workshop.life.as_ref().map(|s|s.view(&self.rules)),
            "wearable":view.backpack.iter().map(|slot|slot.as_ref().is_some_and(|s|self.rules.catalog.equipment(&s.item).is_some())).collect::<Vec<_>>(),
            "edible":view.backpack.iter().map(|slot|slot.as_ref().is_some_and(|s|self.rules.catalog.food(&s.item).is_some())).collect::<Vec<_>>(),
            "mining":self.input.percent(),"items":view,"nearby":nearby,"output":output,
            "full":self.rules.processor().full(&view.workshop.kiln),
            "progress":self.kiln_progress()
        })
        .to_string()
    }
    pub fn inventory_action(&mut self, json: &str) -> bool {
        if !self.permissions.use_items || self.epoch == 0 || self.dead() {
            return false;
        }
        let Ok(action) = serde_json::from_str(json) else {
            return false;
        };
        let mut next = self.items.clone();
        next.backpack
            .resize(next.backpack.len().max(self.rules.capacity), None);
        if next
            .apply(
                action,
                self.actor.body.origin().0.0,
                (self.instance != self.start_id).then_some(&self.instance),
                &self.rules,
            )
            .is_none()
        {
            return false;
        }
        self.input.cancel();
        self.items = next;
        true
    }
}

impl Play {
    pub(super) fn loot(&mut self, position: [i64; 3], stack: Stack) -> Option<()> {
        let ground = &mut self.items.workshop.ground;
        if ground.len() >= 256 {
            return None;
        }
        ground.push(Drop {
            instance: (self.instance != self.start_id).then(|| self.instance.clone()),
            position,
            stack,
        });
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inventory_transactions_are_atomic_and_personal() {
        let mut p = Play::new(42, true);
        let before = p.items();
        assert!(
            !p.inventory_action(r#"{"move":{"from":["backpack",0],"to":["grid",4],"one":false}}"#)
        );
        assert!(!p.inventory_action(r#""craft""#));
        assert_eq!(p.items(), before);
        assert!(p.inventory_action(r#"{"drop":["backpack",0]}"#));
        let saved = p.items();
        assert!(p.restore_items(&saved));
        p.items.workshop.ground[0].position[0] += 3;
        assert!(!p.inventory_action(r#"{"pickup":0}"#));
        assert!(p.restore_items(&saved));
        assert!(p.inventory_action(r#"{"pickup":0}"#));
        assert!(!p.inventory_action(r#"{"pickup":0}"#));
        assert_eq!(p.items.backpack[0].as_ref().unwrap().count.get(), 12);
        let mut corrupt: serde_json::Value = serde_json::from_str(&saved).unwrap();
        corrupt["workshop"]["ground"][0]["stack"]["count"] = 0.into();
        assert!(!p.restore_items(&corrupt.to_string()));
        assert!(p.items.workshop.ground.is_empty());
    }
    fn stack(name: &str, n: u16) -> Slot {
        Some(Stack {
            item: format!("craftverse:{name}").try_into().unwrap(),
            count: n.try_into().unwrap(),
            durability: None,
        })
    }
    #[test]
    fn fixed_shape_accepts_both_tag_members_and_rejects_wrong_layout_or_shortage() {
        let (book, _) = craftverse_content::default_workshop();
        for wood in ["plank", "cedar"] {
            let mut grid = [stack("rock", 3), None, stack(wood, 1), None];
            let mut bag = [None];
            assert!(book.craft(&mut grid, &mut bag));
            assert_eq!(bag[0].as_ref().unwrap().durability, Some(64));
            assert_eq!(grid, [stack("rock", 1), None, None, None]);
        }
        for mut grid in [
            [stack("rock", 2), stack("cedar", 1), None, None],
            [stack("rock", 2), None, stack("leaves", 1), None],
            [stack("rock", 1), None, stack("cedar", 1), None],
            [stack("rock", 2), None, stack("cedar", 1), stack("soil", 1)],
        ] {
            let before = grid.clone();
            assert!(!book.craft(&mut grid, &mut [None]));
            assert_eq!(grid, before);
        }
    }
    #[test]
    fn shapeless_matches_both_orders_but_rejects_insufficient_material() {
        let (book, _) = craftverse_content::default_workshop();
        for (a, b) in [(0, 3), (3, 0)] {
            let mut grid = [None, None, None, None];
            grid[a] = stack("soil", 1);
            grid[b] = stack("leaves", 1);
            let before = grid.clone();
            let mut bag = [None];
            assert!(!book.craft(&mut grid, &mut bag));
            assert_eq!(grid, before);
            grid[a] = stack("soil", 2);
            assert!(book.craft(&mut grid, &mut bag));
            assert_eq!(bag, [stack("grass", 2)]);
            assert!(grid.iter().all(Option::is_none));
        }
    }
    #[test]
    fn output_and_returned_jar_must_both_fit() {
        let (book, _) = craftverse_content::default_workshop();
        let mut grid = [None, stack("resin", 2), None, stack("plank", 1)];
        let before = grid.clone();
        let mut bag = [stack("lamp", 63)];
        assert!(!book.craft(&mut grid, &mut bag));
        assert_eq!(bag, [stack("lamp", 63)]);
        assert_eq!(grid, before);
        let mut bag = [None, None];
        assert!(book.craft(&mut grid, &mut bag));
        assert_eq!(bag, [stack("lamp", 1), stack("jar", 1)]);
        assert_eq!(grid, [None, stack("resin", 1), None, None]);
        assert!(!book.craft(&mut grid, &mut bag));
        let mut grid = [None, None, None, stack("cedar", 1)];
        let mut full = [stack("plank", 63)];
        assert!(!book.craft(&mut grid, &mut full));
        assert_eq!(full, [stack("plank", 63)]);
        assert_eq!(grid[3], stack("cedar", 1));
    }
    #[test]
    fn kiln_reload_continues_on_the_exact_step_and_full_output_spends_nothing() {
        let mut p = Play::new(42, true);
        let before = p.items();
        assert!(
            !p.inventory_action(r#"{"move":{"from":["backpack",0],"to":["kiln",0],"one":true}}"#)
        );
        assert_eq!(p.items(), before);
        let k = &mut p.items.workshop.kiln;
        k.slots[0] = stack("soil", 3);
        assert!(!p.rules.processor().step(k));
        k.slots[1] = stack("plank", 2);
        k.output = stack("brick", 63);
        for _ in 0..179 {
            assert!(p.step(0., 0., 0., false, false, false));
        }
        let saved = p.items();
        let mut next = Play::new(42, true);
        assert!(next.restore_items(&saved));
        assert_eq!(next.items(), saved);
        assert!(next.step(0., 0., 0., false, false, false));
        let k = &next.items.workshop.kiln;
        assert_eq!(k.output, stack("brick", 64));
        assert_eq!(k.slots, [stack("soil", 2), stack("plank", 1)]);
        let full = next.items();
        for _ in 0..360 {
            assert!(!next.rules.processor().step(&mut next.items.workshop.kiln));
        }
        assert_eq!(next.items(), full);
        assert!(next.inventory_action(r#""collect""#));
        assert!(!next.inventory_action(r#""collect""#));
        assert!(next.rules.processor().step(&mut next.items.workshop.kiln));
        assert!(next.inventory_action(r#"{"quick":["kiln",1]}"#));
        assert_eq!(next.items.workshop.kiln.elapsed, 0);
        assert!(!next.rules.processor().step(&mut next.items.workshop.kiln));
        for invalid in [
            saved.replace("\"elapsed\":179", "\"elapsed\":180"),
            saved.replace("craftverse:brick", "craftverse:soil"),
            saved.replace("craftverse:plank", "craftverse:rock"),
        ] {
            assert!(!next.restore_items(&invalid));
        }
    }

    #[test]
    fn independent_press_runs_through_personal_actions_and_save_restore() {
        let create = || {
            macro_rules! source {
                ($path:literal) => {
                    include_str!(concat!("../../../../mod_sdk/examples/salt-coast/", $path))
                };
            }
            let selection = serde_json::json!({
                "root":"coast",
                "roots":{"coast":"*"},
                "packages":[{
                    "manifest":source!("manifest.json"),
                    "game":source!("game.json"),
                    "digest":"fixture",
                    "files":{
                        "data/blocks/brine.json":source!("data/blocks/brine.json"),
                        "data/blocks/crust.json":source!("data/blocks/crust.json"),
                        "data/blocks/salt_brick.json":source!("data/blocks/salt_brick.json"),
                        "data/workshop.json":source!("data/workshop.json"),
                        "data/worldgen.json":source!("data/worldgen.json")
                    }
                }]
            });
            let p = Play::open(42, false, false, &selection.to_string()).unwrap();
            assert_eq!(p.instance(), "coast:inlet");
            assert!(p.landmarks(ChunkPos(p.home.0 + 3, p.home.1)).is_empty());
            p
        };
        let mut p = create();
        let old = p.items();
        assert!(
            !p.inventory_action(r#"{"move":{"from":["backpack",0],"to":["kiln",0],"one":false}}"#)
        );
        assert_eq!(old, p.items());
        for _ in 0..2 {
            assert!(p.inventory_action(
                r#"{"move":{"from":["backpack",0],"to":["kiln",0],"one":true}}"#
            ));
        }
        p.step(0., 0., 0., false, false, false);
        let mut q = create();
        assert!(q.restore_items(&p.items()));
        assert_eq!(q.kiln_progress(), 33);
        for _ in 0..2 {
            q.step(0., 0., 0., false, false, false);
        }
        assert!(q.inventory_action(r#""collect""#));
        assert!(!q.inventory_action(r#""collect""#));
        assert!(
            q.inventory_action(r#"{"move":{"from":["backpack",0],"to":["grid",0],"one":false}}"#)
        );
        assert!(q.inventory_action(r#""craft""#));
        let bag = &q.items.backpack;
        assert_eq!(bag[1].as_ref().unwrap().item.as_str(), "coast:salt_brick");
        assert_eq!(bag[1].as_ref().unwrap().count.get(), 2);
        assert_eq!(bag[0].as_ref().unwrap().item.as_str(), "coast:wrap");
        let mut default = Play::new(42, false);
        assert!(!default.restore_items(&q.items()));
    }
}
