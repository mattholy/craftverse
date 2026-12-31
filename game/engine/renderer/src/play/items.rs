//! Personal inventory is checkpointed with the player. UI selection never owns a stack.
use super::*;
use craftverse_engine::crafting::Book;
use craftverse_engine::inventory::{Slot, Stack, deposit, transfer};
use craftverse_engine::processing::{Machine, Process};
use std::sync::LazyLock;

// TODO(CV-02): Resolve starter items, limits and recipes from each world instead of global defaults.
static FIRING: LazyLock<Process> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../../content/kiln.json")).unwrap());

static RECIPES: LazyLock<Book> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../content/recipes.json")).unwrap()
});
use serde::{Deserialize, Serialize};

const LIMIT: u16 = 64;
const BAG: usize = 18;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Drop {
    position: [i64; 3],
    stack: Stack,
}
impl Drop {
    fn nearby(&self, feet: [i64; 3]) -> bool {
        self.position
            .iter()
            .zip(feet)
            .all(|(a, b)| a.abs_diff(b) <= 2)
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Workshop {
    chest: [Slot; 12],
    grid: [Slot; 4],
    ground: Vec<Drop>,
    #[serde(default)]
    kiln: Machine,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Items {
    backpack: Vec<Slot>,
    #[serde(default)]
    workshop: Workshop,
}
impl Default for Items {
    fn default() -> Self {
        Self {
            backpack: serde_json::from_str(include_str!("../../../../content/starter.json"))
                .unwrap(),
            workshop: Workshop::default(),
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
    Quick(Address),
    Drop(Address),
    Pickup(usize),
    Craft,
    Collect,
}

impl Items {
    pub(super) fn step(&mut self) -> bool {
        self.workshop.kiln.step(&FIRING, LIMIT)
    }
    fn valid(&self) -> bool {
        let valid_id = |s: &Stack| s.item.as_str().split(':').all(|part| part.len() <= 64);
        self.workshop.kiln.valid(&FIRING, LIMIT)
            && self.backpack.len() <= 256
            && self.backpack.iter().flatten().all(valid_id)
            && self.workshop.ground.len() <= 256
            && self.workshop.ground.iter().all(|d| {
                d.position.iter().all(|n| n.unsigned_abs() < 1 << 30) && valid_id(&d.stack)
            })
            && self
                .workshop
                .chest
                .iter()
                .chain(&self.workshop.grid)
                .flatten()
                .all(|s| valid_id(s) && s.count.get() <= LIMIT)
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
    fn apply(&mut self, action: Action, feet: [i64; 3]) -> Option<()> {
        match action {
            Action::Collect => {
                deposit(&mut self.workshop.kiln.output, &mut self.backpack, LIMIT).then_some(())?;
            }
            Action::Craft => {
                RECIPES
                    .craft(&mut self.workshop.grid, &mut self.backpack, LIMIT)
                    .then_some(())?;
            }
            Action::Move { from, to, one } => {
                if from == to {
                    return None;
                }
                let mut source = self.slot(from)?.take();
                transfer(
                    &mut source,
                    self.slot(to)?,
                    if one { 1 } else { u16::MAX },
                    LIMIT,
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
                deposit(&mut source, target, LIMIT).then_some(())?;
                *self.slot(from)? = source;
            }
            Action::Drop(from) => {
                if self.workshop.ground.len() >= 256 {
                    return None;
                }
                let stack = self.slot(from)?.take()?;
                self.workshop.ground.push(Drop {
                    position: feet,
                    stack,
                });
            }
            Action::Pickup(i) => {
                let d = self.workshop.ground.get(i)?;
                if !d.nearby(feet) {
                    return None;
                }
                let mut stack = Some(d.stack.clone());
                deposit(&mut stack, &mut self.backpack, LIMIT).then_some(())?;
                if let Some(left) = stack {
                    self.workshop.ground[i].stack = left
                } else {
                    self.workshop.ground.remove(i);
                }
            }
        }
        let kiln = &mut self.workshop.kiln;
        if !kiln.loaded() {
            kiln.elapsed = 0;
        }
        kiln.valid(&FIRING, LIMIT).then_some(())
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn restore_items(&mut self, json: &str) -> bool {
        let Ok(items) = serde_json::from_str::<Items>(json) else {
            return false;
        };
        if !items.valid() {
            return false;
        }
        self.items = items;
        true
    }
    pub fn items(&self) -> String {
        serde_json::to_string(&self.items).unwrap()
    }
    pub fn kiln_progress(&self) -> u32 {
        u32::from(self.items.workshop.kiln.elapsed) * 100 / u32::from(FIRING.ticks.get())
    }
    pub fn inventory_view(&self) -> String {
        let feet = self.actor.body.origin().0.0;
        let mut view = self.items.clone();
        view.backpack.resize(view.backpack.len().max(BAG), None);
        let nearby = view
            .workshop
            .ground
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.nearby(feet).then_some(i))
            .collect::<Vec<_>>();
        let output = RECIPES.preview(&view.workshop.grid);
        serde_json::json!({
            "items":view,"nearby":nearby,"output":output,
            "full":view.workshop.kiln.full(&FIRING,LIMIT),
            "progress":self.kiln_progress()
        })
        .to_string()
    }
    pub fn inventory_action(&mut self, json: &str) -> bool {
        let Ok(action) = serde_json::from_str(json) else {
            return false;
        };
        let mut next = self.items.clone();
        next.backpack.resize(next.backpack.len().max(BAG), None);
        if next.apply(action, self.actor.body.origin().0.0).is_none() {
            return false;
        }
        self.items = next;
        true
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
        for wood in ["plank", "cedar"] {
            let mut grid = [stack("rock", 3), None, stack(wood, 1), None];
            let mut bag = [None];
            assert!(RECIPES.craft(&mut grid, &mut bag, LIMIT));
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
            assert!(!RECIPES.craft(&mut grid, &mut [None], LIMIT));
            assert_eq!(grid, before);
        }
    }
    #[test]
    fn shapeless_matches_both_orders_but_rejects_insufficient_material() {
        for (a, b) in [(0, 3), (3, 0)] {
            let mut grid = [None, None, None, None];
            grid[a] = stack("soil", 1);
            grid[b] = stack("leaves", 1);
            let before = grid.clone();
            let mut bag = [None];
            assert!(!RECIPES.craft(&mut grid, &mut bag, LIMIT));
            assert_eq!(grid, before);
            grid[a] = stack("soil", 2);
            assert!(RECIPES.craft(&mut grid, &mut bag, LIMIT));
            assert_eq!(bag, [stack("grass", 2)]);
            assert!(grid.iter().all(Option::is_none));
        }
    }
    #[test]
    fn output_and_returned_jar_must_both_fit() {
        let mut grid = [None, stack("resin", 2), None, stack("plank", 1)];
        let before = grid.clone();
        let mut bag = [stack("lamp", 63)];
        assert!(!RECIPES.craft(&mut grid, &mut bag, LIMIT));
        assert_eq!(bag, [stack("lamp", 63)]);
        assert_eq!(grid, before);
        let mut bag = [None, None];
        assert!(RECIPES.craft(&mut grid, &mut bag, LIMIT));
        assert_eq!(bag, [stack("lamp", 1), stack("jar", 1)]);
        assert_eq!(grid, [None, stack("resin", 1), None, None]);
        assert!(!RECIPES.craft(&mut grid, &mut bag, LIMIT));
        let mut grid = [None, None, None, stack("cedar", 1)];
        let mut full = [stack("plank", 63)];
        assert!(!RECIPES.craft(&mut grid, &mut full, LIMIT));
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
        assert!(!k.step(&FIRING, LIMIT));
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
            assert!(!next.items.step());
        }
        assert_eq!(next.items(), full);
        assert!(next.inventory_action(r#""collect""#));
        assert!(!next.inventory_action(r#""collect""#));
        assert!(next.items.step());
        assert!(next.inventory_action(r#"{"quick":["kiln",1]}"#));
        assert_eq!(next.items.workshop.kiln.elapsed, 0);
        assert!(!next.items.step());
        for invalid in [
            saved.replace("\"elapsed\":179", "\"elapsed\":180"),
            saved.replace("craftverse:brick", "craftverse:soil"),
            saved.replace("craftverse:plank", "craftverse:rock"),
        ] {
            assert!(!next.restore_items(&invalid));
        }
    }
}
