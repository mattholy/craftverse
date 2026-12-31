//! Personal inventory is checkpointed with the player. UI selection never owns a stack.
use super::*;
use craftverse_engine::inventory::{Slot, Stack, deposit, take, transfer};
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
}

impl Items {
    fn valid(&self) -> bool {
        let valid_id = |s: &Stack| s.item.as_str().split(':').all(|part| part.len() <= 64);
        self.backpack.len() <= 256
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
            Group::Grid => self.workshop.grid.get_mut(i),
        }
    }

    fn recipe(&self) -> Option<(usize, Stack)> {
        let mut slots = self
            .workshop
            .grid
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.as_ref()?)));
        let (i, stack) = slots.next()?;
        if slots.next().is_some() || stack.item.as_str() != "craftverse:cedar" {
            return None;
        }
        Some((
            i,
            Stack {
                item: "craftverse:plank".to_owned().try_into().unwrap(),
                count: 4.try_into().unwrap(),
                durability: None,
            },
        ))
    }

    // Mutate only the candidate. Invalid addresses, a failed exchange or a
    // partial craft output discard the entire candidate before publication.
    fn apply(&mut self, action: Action, feet: [i64; 3]) -> Option<()> {
        match action {
            Action::Craft => {
                let (i, output) = self.recipe()?;
                let mut result = Some(output);
                deposit(&mut result, &mut self.backpack, LIMIT);
                if result.is_some() {
                    return None;
                }
                take(&mut self.workshop.grid[i], 1)?;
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
        Some(())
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
        let output = view.recipe().map(|(_, s)| s);
        serde_json::json!({"items":view,"nearby":nearby,"output":output}).to_string()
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
}
