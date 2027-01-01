//! Automatic placement works on a private copy of both inventories.
use super::{Crafting, Ingredient, MAX, Recipe};
use crate::{
    inventory::{Slot, deposit, take},
    registry::StableId,
};
use std::collections::BTreeMap;

#[derive(Default)]
struct Stock {
    cells: usize,
    count: u32,
    grid: u32,
    limit: u32,
    // Units required to exhaust each backpack stack after the old grid.
    ends: Vec<u32>,
}

impl Stock {
    // Unused material in the old grid must fit back in the backpack. Among
    // equivalent tag members prefer the choice leaving the most slots free.
    fn saved_slots(&self, used: u32) -> usize {
        let overflow = self
            .count
            .saturating_sub(self.limit * self.ends.len() as u32);
        let returned =
            overflow.div_ceil(self.limit) - overflow.saturating_sub(used).div_ceil(self.limit);
        returned as usize + self.ends.partition_point(|&end| end <= used)
    }
}

#[derive(Clone, Copy, Default)]
struct Plan<'a> {
    saved: usize,
    reused: u32,
    items: [Option<&'a StableId>; MAX],
}

// A cell takes one material, but a material can supply several cells. Track
// the best allocation per subset of fulfilled needs, never all tag permutations.
fn reserve<'a>(
    needs: &[(usize, &Ingredient)],
    stock: BTreeMap<&'a StableId, Stock>,
) -> Option<Plan<'a>> {
    let full = (1usize << needs.len()) - 1;
    let mut costs = vec![0; full + 1];
    for mask in 1..=full {
        costs[mask] =
            costs[mask & (mask - 1)] + u32::from(needs[mask.trailing_zeros() as usize].1.count());
    }
    // At most 512 states and 3^9 subset transitions per distinct candidate.
    // Descending iteration prevents using a material's supply twice.
    let mut best = vec![None; full + 1];
    best[0] = Some(Plan::default());
    for (id, supply) in stock {
        if supply.cells == 0 {
            continue;
        }
        for done in (0..full).rev() {
            let Some(base) = best[done] else { continue };
            let free = supply.cells & !done;
            let mut subset = free;
            while subset != 0 {
                let cost = costs[subset];
                if cost <= supply.count {
                    let saved = base.saved + supply.saved_slots(cost);
                    let reused = base.reused + cost.min(supply.grid);
                    let dest = &mut best[done | subset];
                    if dest.is_none_or(|prev| (prev.saved, prev.reused) < (saved, reused)) {
                        let mut items = base.items;
                        for (i, slot) in items.iter_mut().enumerate().take(needs.len()) {
                            if subset & (1 << i) != 0 {
                                *slot = Some(id);
                            }
                        }
                        *dest = Some(Plan {
                            saved,
                            reused,
                            items,
                        });
                    }
                }
                subset = (subset - 1) & free;
            }
        }
    }
    best[full]
}

impl<const N: usize> Crafting<'_, N> {
    pub(super) fn plan(
        &self,
        recipe: &Recipe,
        grid: &[Slot; N],
        bag: &[Slot],
    ) -> Option<([Slot; N], Vec<Slot>)> {
        let needs = recipe
            .pattern
            .cells::<N>()
            .into_iter()
            .enumerate()
            .filter_map(|(i, need)| Some((i, need?)))
            .collect::<Vec<_>>();
        let sources: Vec<_> = grid.iter().chain(bag).collect();
        // Consume the grid first. Taking the smallest remaining stacks first
        // frees the maximum number of slots without moving unrelated items.
        let mut order: Vec<_> = (0..sources.len())
            .filter(|&i| sources[i].is_some())
            .collect();
        order.sort_by_key(|&i| (i >= N, sources[i].as_ref().unwrap().count));
        let mut stock = BTreeMap::<&StableId, Stock>::new();
        for &i in &order {
            let stack = sources[i].as_ref()?;
            if !self.book.valid(stack) {
                return None;
            }
            let supply = stock.entry(&stack.item).or_default();
            supply.limit = u32::from(self.book.limit(sources[i]));
            supply.count += u32::from(stack.count.get());
            if i < N {
                supply.grid = supply.count;
            } else {
                supply.ends.push(supply.count);
            }
        }
        for (i, (_, need)) in needs.iter().enumerate() {
            let mut possible = false;
            for id in need.members(&self.book.tags) {
                if let Some(s) = stock.get_mut(id)
                    && s.count >= u32::from(need.count())
                {
                    s.cells |= 1 << i;
                    possible = true;
                }
            }
            if !possible {
                return None;
            }
        }
        let plan = reserve(&needs, stock)?;
        let mut pool: Vec<_> = sources.into_iter().cloned().collect();
        let mut next = std::array::from_fn(|_| None);
        for ((index, need), id) in needs.into_iter().zip(plan.items) {
            let id = id?;
            let mut left = need.count();
            for &i in &order {
                let slot = &mut pool[i];
                let Some(src) = slot.as_ref().filter(|s| &s.item == id) else {
                    continue;
                };
                let n = left.min(src.count.get());
                let mut part = take(slot, n)?;
                left -= n;
                if left == 0 {
                    // Durable items have a stack limit of one.
                    part.count = need.count().try_into().ok()?;
                    next[index] = Some(part);
                    break;
                }
            }
            next[index].as_ref()?;
        }
        let (old, remaining) = pool.split_at_mut(N);
        for slot in old {
            deposit(slot, remaining, self.book.limit(slot));
            if slot.is_some() {
                return None;
            }
        }
        Some((next, pool.split_off(N)))
    }
}
