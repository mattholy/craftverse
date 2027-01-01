//! Exact 2×2 recipes. Every occupied cell must match one ingredient.
use crate::{
    inventory::{Slot, Stack, deposit, take},
    registry::StableId,
    workshop::Workshop,
};
use serde::Deserialize;
use std::{collections::BTreeMap, num::NonZeroU16};

type Tags = BTreeMap<StableId, Vec<StableId>>;
type Grid = [Slot; 4];
type Costs = [u16; 4];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Recipe {
    pub id: StableId,
    pub pattern: Pattern,
    pub output: Stack,
    pub remainder: Slot,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Pattern {
    Fixed([Option<Ingredient>; 4]),
    Any(Vec<Ingredient>),
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum Ingredient {
    Item { item: StableId, count: NonZeroU16 },
    Tag { tag: StableId, count: NonZeroU16 },
}
impl Ingredient {
    pub fn count(&self) -> u16 {
        match self {
            Self::Item { count, .. } | Self::Tag { count, .. } => count.get(),
        }
    }
    pub fn reference(&self) -> &StableId {
        match self {
            Self::Item { item, .. } => item,
            Self::Tag { tag, .. } => tag,
        }
    }
    pub fn members<'a>(&'a self, tags: &'a Tags) -> &'a [StableId] {
        match self {
            Self::Item { item, .. } => std::slice::from_ref(item),
            Self::Tag { tag, .. } => tags.get(tag).map_or(&[], Vec::as_slice),
        }
    }
    pub fn intersects(&self, other: &Self, tags: &Tags) -> bool {
        self.members(tags)
            .iter()
            .any(|id| other.members(tags).contains(id))
    }
    pub fn accepts(&self, stack: &Stack, tags: &Tags) -> bool {
        stack.count.get() >= self.count() && self.members(tags).contains(&stack.item)
    }
}

// Minimum counts have already been checked against each member's stack limit.
// Overlap reduces to finding a common item in every jointly occupied slot.
fn pair(left: &[Ingredient], right: &[&Ingredient], used: u8, tags: &Tags) -> bool {
    let Some((head, tail)) = left.split_first() else {
        return true;
    };
    right.iter().enumerate().any(|(i, r)| {
        used & (1 << i) == 0 && head.intersects(r, tags) && pair(tail, right, used | (1 << i), tags)
    })
}
impl Pattern {
    pub fn overlaps(&self, other: &Self, tags: &Tags) -> bool {
        match (self, other) {
            (Self::Fixed(a), Self::Fixed(b)) => a.iter().zip(b).all(|(a, b)| match (a, b) {
                (None, None) => true,
                (Some(i), Some(j)) => i.intersects(j, tags),
                _ => false,
            }),
            (Self::Any(a), Self::Any(b)) => {
                a.len() == b.len() && pair(a, &b.iter().collect::<Vec<_>>(), 0, tags)
            }
            (Self::Any(a), Self::Fixed(b)) | (Self::Fixed(b), Self::Any(a)) => {
                let needs: Vec<_> = b.iter().flatten().collect();
                a.len() == needs.len() && pair(a, &needs, 0, tags)
            }
        }
    }
}

// A broad tag can overlap an exact ingredient. Reconsider its slot instead
// of greedily rejecting the recipe. At most 4! assignments.
fn assign(needs: &[Ingredient], grid: &Grid, tags: &Tags, costs: Costs) -> Option<Costs> {
    let Some((head, tail)) = needs.split_first() else {
        return Some(costs);
    };
    grid.iter().enumerate().find_map(|(i, slot)| {
        if costs[i] != 0 || !head.accepts(slot.as_ref()?, tags) {
            return None;
        }
        let mut next = costs;
        next[i] = head.count();
        assign(tail, grid, tags, next)
    })
}

impl Pattern {
    fn costs(&self, grid: &Grid, tags: &Tags) -> Option<Costs> {
        let count = grid.iter().flatten().count();
        if count == 0 {
            return None;
        }
        match self {
            Self::Any(needs) if needs.len() == count => assign(needs, grid, tags, [0; 4]),
            Self::Any(_) => None,
            Self::Fixed(shape) => {
                let mut costs = [0; 4];
                for i in 0..4 {
                    match (&shape[i], &grid[i]) {
                        (None, None) => (),
                        (Some(need), Some(stack)) if need.accepts(stack, tags) => {
                            costs[i] = need.count()
                        }
                        _ => return None,
                    }
                }
                Some(costs)
            }
        }
    }
}

#[derive(serde::Serialize)]
pub struct BookEntry<'a> {
    id: &'a StableId,
    output: &'a Stack,
    inputs: [Option<Choices<'a>>; 4],
    available: bool,
    category: &'static str,
}

#[derive(serde::Serialize)]
struct Choices<'a> {
    items: &'a [StableId],
    count: u16,
}

impl Pattern {
    fn cells(&self) -> [Option<&Ingredient>; 4] {
        match self {
            Self::Fixed(shape) => shape.each_ref().map(Option::as_ref),
            Self::Any(needs) => std::array::from_fn(|i| needs.get(i)),
        }
    }
}

// Reserve from a common pool so split stacks can be combined and a tag
// cannot steal the only alternative for another cell. Only one matching
// stack kind is needed per cell (tools have a stack limit of one).
fn reserve(
    needs: &[(usize, &Ingredient)],
    tags: &Tags,
    pool: &mut [Slot],
    grid: &mut Grid,
) -> bool {
    let Some((&(index, need), rest)) = needs.split_first() else {
        return true;
    };
    for id in need.members(tags) {
        let mut left = need.count();
        let mut used = Vec::new();
        for (i, slot) in pool.iter_mut().enumerate() {
            let Some(s) = slot.as_ref().filter(|s| &s.item == id) else {
                continue;
            };
            let n = left.min(s.count.get());
            let part = take(slot, n).unwrap();
            used.push((i, part));
            left -= n;
            if left == 0 {
                break;
            }
        }
        if left == 0 {
            let mut stack = used[0].1.clone();
            stack.count = need.count().try_into().unwrap();
            grid[index] = Some(stack);
            if reserve(rest, tags, pool, grid) {
                return true;
            }
            grid[index] = None;
        }
        for (i, mut stack) in used {
            if let Some(other) = &pool[i] {
                stack.count = stack.count.checked_add(other.count.get()).unwrap();
            }
            pool[i] = Some(stack);
        }
    }
    false
}

impl Workshop {
    fn plan(&self, recipe: &Recipe, grid: &Grid, bag: &[Slot]) -> Option<(Grid, Vec<Slot>)> {
        let mut needs = recipe
            .pattern
            .cells()
            .into_iter()
            .enumerate()
            .filter_map(|(i, need)| Some((i, need?)))
            .collect::<Vec<_>>();
        needs.sort_by_key(|(_, need)| need.members(&self.tags).len());
        let mut pool = grid.iter().chain(bag).cloned().collect::<Vec<_>>();
        let mut next = Grid::default();
        if !reserve(&needs, &self.tags, &mut pool, &mut next) {
            return None;
        }
        let (old, remaining) = pool.split_at_mut(4);
        for slot in old {
            deposit(slot, remaining, self.limit(slot));
            if slot.is_some() {
                return None;
            }
        }
        Some((next, pool.split_off(4)))
    }
    pub fn recipe_book(&self, grid: &Grid, bag: &[Slot]) -> Vec<BookEntry<'_>> {
        self.recipes
            .iter()
            .map(|r| {
                let item = self.item(r.output.item.as_str()).unwrap();
                BookEntry {
                    id: &r.id,
                    output: &r.output,
                    inputs: r.pattern.cells().map(|cell| {
                        cell.map(|need| Choices {
                            items: need.members(&self.tags),
                            count: need.count(),
                        })
                    }),
                    available: self.plan(r, grid, bag).is_some(),
                    category: if item.places.is_some() {
                        "building"
                    } else if item.durability.is_some() || self.equipment(&item.id).is_some() {
                        "equipment"
                    } else {
                        "misc"
                    },
                }
            })
            .collect()
    }
    pub fn place_recipe(&self, id: &StableId, grid: &mut Grid, bag: &mut [Slot]) -> Option<()> {
        let recipe = self.recipes.iter().find(|r| &r.id == id)?;
        let (next, remaining) = self.plan(recipe, grid, bag)?;
        bag.clone_from_slice(&remaining);
        *grid = next;
        Some(())
    }

    fn find(&self, grid: &Grid) -> Option<(&Recipe, Costs)> {
        if !grid.iter().flatten().all(|s| self.valid(s)) {
            return None;
        }
        self.recipes
            .iter()
            .find_map(|r| Some((r, r.pattern.costs(grid, &self.tags)?)))
    }
    pub fn preview(&self, grid: &Grid) -> Option<&Stack> {
        Some(&self.find(grid)?.0.output)
    }
    /// Recheck the live grid and reserve space for every product before
    /// consuming any input, including when only the remainder would overflow.
    pub fn craft(&self, grid: &mut Grid, bag: &mut [Slot]) -> bool {
        let Some((recipe, costs)) = self.find(grid) else {
            return false;
        };
        if !bag.iter().flatten().all(|s| self.valid(s)) {
            return false;
        }
        let mut next = bag.to_vec();
        for product in std::iter::once(&recipe.output).chain(&recipe.remainder) {
            let mut result = Some(product.clone());
            let limit = self.limit(&result);
            deposit(&mut result, &mut next, limit);
            if result.is_some() {
                return false;
            }
        }
        for (slot, n) in grid.iter_mut().zip(costs) {
            if n > 0 {
                take(slot, n);
            }
        }
        bag.clone_from_slice(&next);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_tags_can_be_reassigned_but_slots_cannot_be_reused() {
        let tags: Tags =
            serde_json::from_str(r#"{"a:tag:wood":["a:item:log","a:item:board"]}"#).unwrap();
        let pattern: Pattern = serde_json::from_str(
            r#"{"any":[{"tag":"a:tag:wood","count":1},{"item":"a:item:log","count":1}]}"#,
        )
        .unwrap();
        let mut grid: Grid =
            serde_json::from_str(r#"[{"item":"a:item:log","count":2},null,null,null]"#).unwrap();
        assert!(pattern.costs(&grid, &tags).is_none());
        grid[3] = serde_json::from_str(r#"{"item":"a:item:board","count":1}"#).unwrap();
        assert_eq!(pattern.costs(&grid, &tags), Some([1, 0, 0, 1]));
    }
}
