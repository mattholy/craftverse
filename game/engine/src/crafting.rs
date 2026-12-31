//! Exact 2×2 recipes. Every occupied cell must match one ingredient.
use crate::{
    inventory::{Slot, Stack, deposit, take},
    registry::StableId,
};
use serde::Deserialize;
use std::{collections::BTreeMap, num::NonZeroU16};

type Tags = BTreeMap<StableId, Vec<StableId>>;
type Grid = [Slot; 4];
type Costs = [u16; 4];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    tags: Tags,
    recipes: Vec<Recipe>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    pattern: Pattern,
    output: Stack,
    remainder: Slot,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Pattern {
    Fixed([Option<Ingredient>; 4]),
    Any(Vec<Ingredient>),
}
#[derive(Deserialize)]
struct Ingredient {
    #[serde(flatten)]
    kind: Kind,
    count: NonZeroU16,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Item(StableId),
    Tag(StableId),
}

impl Ingredient {
    fn accepts(&self, stack: &Stack, tags: &Tags) -> bool {
        stack.count >= self.count
            && match &self.kind {
                Kind::Item(id) => id == &stack.item,
                Kind::Tag(id) => tags
                    .get(id)
                    .is_some_and(|values| values.contains(&stack.item)),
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
        next[i] = head.count.get();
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
                            costs[i] = need.count.get()
                        }
                        _ => return None,
                    }
                }
                Some(costs)
            }
        }
    }
}

impl Book {
    fn find(&self, grid: &Grid) -> Option<(&Recipe, Costs)> {
        self.recipes
            .iter()
            .find_map(|r| Some((r, r.pattern.costs(grid, &self.tags)?)))
    }
    pub fn preview(&self, grid: &Grid) -> Option<&Stack> {
        Some(&self.find(grid)?.0.output)
    }
    /// Recheck the live grid and reserve space for every product before
    /// consuming any input, including when only the remainder would overflow.
    pub fn craft(&self, grid: &mut Grid, bag: &mut [Slot], limit: u16) -> bool {
        let Some((recipe, costs)) = self.find(grid) else {
            return false;
        };
        let mut next = bag.to_vec();
        for product in std::iter::once(&recipe.output).chain(&recipe.remainder) {
            let mut result = Some(product.clone());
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
        let book: Book = serde_json::from_str(
            r#"{
          "tags":{"a:wood":["a:log","a:board"]},
          "recipes":[{"pattern":{"any":[{"tag":"a:wood","count":1},{"item":"a:log","count":1}]},
          "output":{"item":"a:box","count":1}}]
        }"#,
        )
        .unwrap();
        let mut grid: Grid =
            serde_json::from_str(r#"[{"item":"a:log","count":2},null,null,null]"#).unwrap();
        assert!(book.preview(&grid).is_none());
        grid[3] = serde_json::from_str(r#"{"item":"a:board","count":1}"#).unwrap();
        assert!(book.craft(&mut grid, &mut [None], 64));
        assert_eq!(grid[0].as_ref().unwrap().count.get(), 1);
        assert!(grid[3].is_none());
    }
}
