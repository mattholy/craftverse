//! Slots have a single owner. Empty slots are None, never zero-sized stacks.
use crate::registry::StableId;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    #[serde(deserialize_with = "item_id")]
    pub item: StableId,
    pub count: NonZeroU16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durability: Option<u16>,
}
pub type Slot = Option<Stack>;

fn item_id<'de, D: serde::Deserializer<'de>>(input: D) -> Result<StableId, D::Error> {
    StableId::deserialize(input)?
        .require("item")
        .map_err(serde::de::Error::custom)
}

impl Stack {
    pub fn matches(&self, other: &Self) -> bool {
        self.item == other.item && self.durability == other.durability
    }
}

/// Consume only if the entire amount is present.
pub fn take(slot: &mut Slot, amount: u16) -> Slot {
    let stack = slot.as_mut()?;
    let count = NonZeroU16::new(amount)?;
    let left = stack.count.get().checked_sub(amount)?;
    let part = Stack {
        count,
        ..stack.clone()
    };
    if let Some(n) = NonZeroU16::new(left) {
        stack.count = n;
    } else {
        *slot = None;
    }
    Some(part)
}

/// Only a single equipped tool wears. Exhaustion removes it exactly once.
pub fn wear(slot: &mut Slot, amount: u16) -> bool {
    let Some(tool) = slot else { return false };
    let Some(value) = tool.durability else {
        return false;
    };
    if tool.count.get() != 1 || amount == 0 {
        return false;
    }
    if amount >= value {
        *slot = None
    } else {
        tool.durability = Some(value - amount)
    }
    true
}

/// Move up to the requested amount. Only explicit whole-stack moves can swap.
/// Ground drops use the same operation as container slots. A full destination
/// leaves the overflow at the source, including oversized legacy stacks.
pub fn transfer(from: &mut Slot, to: &mut Slot, amount: u16, limit: u16, swap: bool) -> bool {
    let Some(stack) = from else { return false };
    let size = stack.count.get();
    if let Some(target) = to
        && !target.matches(stack)
    {
        if !swap || amount < size || size > limit || target.count.get() > limit {
            return false;
        }
        std::mem::swap(from, to);
        return true;
    }
    let occupied = to.as_ref().map_or(0, |v| v.count.get());
    let moved = amount.min(size).min(limit.saturating_sub(occupied));
    let Some(mut part) = take(from, moved) else {
        return false;
    };
    part.count = NonZeroU16::new(occupied + moved).unwrap();
    *to = Some(part);
    true
}

/// Fill compatible stacks first, then free slots. No eviction on pickup.
pub fn deposit(from: &mut Slot, slots: &mut [Slot], limit: u16) -> bool {
    let mut changed = false;
    for empty in [false, true] {
        for slot in slots.iter_mut().filter(|s| s.is_none() == empty) {
            changed |= transfer(from, slot, limit, limit, false);
            if from.is_none() {
                return changed;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stack(n: u16, durability: Option<u16>) -> Slot {
        Some(Stack {
            item: "test:item:tool".to_owned().try_into().unwrap(),
            count: n.try_into().unwrap(),
            durability,
        })
    }

    #[test]
    fn split_merge_swap_drop_and_partial_pickup() {
        let mut bag = [stack(64, None), None];
        let mut ground = None;
        assert!(transfer(&mut bag[0], &mut ground, 17, 64, false));
        assert_eq!(bag[0], stack(47, None));
        bag[1] = stack(63, Some(0));
        assert!(!transfer(&mut ground, &mut bag[1], 1, 64, true));
        assert!(transfer(&mut ground, &mut bag[1], 63, 64, true));
        assert_eq!(bag[1], stack(17, None));
        assert!(!deposit(&mut ground, &mut bag, 64));
        assert!(transfer(&mut bag[1], &mut ground, 64, 64, true));
        assert!(deposit(&mut ground, &mut bag, 64));
        assert_eq!(bag, [stack(64, None), stack(63, Some(0))]);
        assert_eq!(ground, None);
        ground = stack(3, Some(0));
        assert!(deposit(&mut ground, &mut bag, 64));
        assert_eq!(ground, stack(2, Some(0)));
        assert_eq!(bag[1], stack(64, Some(0)));
    }

    #[test]
    fn stacks_do_not_accept_block_or_untyped_ids() {
        for wrong in ["test:block:tool", "test:tool", "test:entity:tool"] {
            let stack = serde_json::json!({"item":wrong, "count":1});
            assert!(serde_json::from_value::<Stack>(stack).is_err());
        }
        let actual =
            serde_json::from_str::<Stack>(r#"{"item":"test:item:tool","count":1}"#).unwrap();
        assert_eq!(Some(actual), stack(1, None));
    }

    #[test]
    fn durability_is_part_of_stack_identity() {
        let mut tool = stack(1, Some(42));
        let mut other = stack(1, Some(41));
        assert!(!transfer(&mut tool, &mut other, 1, 64, false));
        assert!(wear(&mut tool, 1));
        assert_eq!(tool, other);
        assert!(wear(&mut tool, 41));
        assert!(!wear(&mut tool, 1));
        assert_eq!(tool, None);
        assert_eq!(take(&mut other, 2), None);
        assert_eq!(other, stack(1, Some(41)));
        assert!(serde_json::from_str::<Stack>(r#"{"item":"a:item:b","count":0}"#).is_err());
    }

    #[test]
    fn arbitrary_moves_conserve_each_grade_even_at_integer_limits() {
        let mut slots = [
            stack(u16::MAX, None),
            stack(7, Some(2)),
            stack(14, Some(3)),
            None,
            None,
        ];
        let mut seed = 123u32;
        for _ in 0..10000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let [a, b, c, d] = seed.to_ne_bytes();
            let (i, j) = (a as usize % slots.len(), b as usize % slots.len());
            if i == j {
                continue;
            }
            let mut src = slots[i].take();
            transfer(
                &mut src,
                &mut slots[j],
                c.into(),
                if d & 1 == 0 { 64 } else { u16::MAX },
                d & 2 != 0,
            );
            slots[i] = src;
            for (grade, expected) in [(None, 65535), (Some(2), 7), (Some(3), 14)] {
                assert_eq!(
                    slots
                        .iter()
                        .flatten()
                        .filter(|s| s.durability == grade)
                        .map(|s| u32::from(s.count.get()))
                        .sum::<u32>(),
                    expected
                );
            }
        }
    }
}
