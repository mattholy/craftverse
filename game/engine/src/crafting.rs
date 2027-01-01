//! Recipe selection, placement and settlement share a host-selected grid and station.
mod placement;
use crate::{
    inventory::{Slot, Stack, take},
    registry::StableId,
    workshop::{UseKind, Workshop},
};
use serde::Deserialize;
use std::{collections::BTreeMap, num::NonZeroU16};

type Tags = BTreeMap<StableId, Vec<StableId>>;
type Grid = [Slot; 4];
const MAX: usize = 9;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Recipe {
    pub id: StableId,
    pub workbench: Option<StableId>,
    pub pattern: Pattern,
    pub output: Stack,
    pub remainder: Slot,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Pattern {
    Fixed(Vec<Option<Ingredient>>),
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

impl Recipe {
    pub fn conflicts(&self, other: &Self, tags: &Tags) -> bool {
        if let (Some(a), Some(b)) = (&self.workbench, &other.workbench)
            && a != b
        {
            return false;
        }
        // Every personal recipe can also be used on the larger grid.
        self.pattern.overlaps(&other.pattern, tags)
    }
}

fn side(len: usize) -> usize {
    match len {
        4 => 2,
        9 => 3,
        _ => unreachable!("validated grid size"),
    }
}

// Match the occupied bounding rectangles. Translation and horizontal reflection
// are allowed. Equal occupied counts also rule out extra items inside any hole.
fn aligned<T>(
    shape: &[Option<Ingredient>],
    target: &[Option<T>],
    accepts: impl Fn(&Ingredient, &T) -> bool,
) -> Option<[u16; MAX]> {
    fn bounds<T>(cells: &[Option<T>]) -> (usize, usize, usize, usize) {
        let w = side(cells.len());
        let (mut x, mut y, mut right, mut count) = (w, w, 0, 0);
        for (i, cell) in cells.iter().enumerate() {
            if cell.is_some() {
                x = x.min(i % w);
                right = right.max(i % w);
                y = y.min(i / w);
                count += 1;
            }
        }
        (x, y, right, count)
    }

    let (x, y, right, count) = bounds(shape);
    let (tx, ty, end, n) = bounds(target);
    if count == 0 || n != count || end - tx != right - x {
        return None;
    }
    let from = side(shape.len());
    let to = side(target.len());
    for mirror in [false, true] {
        let mut costs = [0; MAX];
        let matches = shape.iter().enumerate().all(|(i, cell)| {
            let Some(need) = cell else { return true };
            let col = if mirror {
                right - i % from
            } else {
                i % from - x
            };
            let dest = (ty + i / from - y) * to + tx + col;
            if target
                .get(dest)
                .and_then(Option::as_ref)
                .is_some_and(|t| accepts(need, t))
            {
                costs[dest] = need.count();
                true
            } else {
                false
            }
        });
        if matches {
            return Some(costs);
        }
    }
    None
}

// Bipartite matching for both shapeless recipes and load-time ambiguity.
// Build at most 81 edges, then search an augmenting path per ingredient.
// A broad tag can be moved aside for a later, more specific requirement.
fn pair<T>(
    needs: &[Ingredient],
    slots: &[&T],
    compatible: impl Fn(&Ingredient, &T) -> bool,
) -> Option<[u16; MAX]> {
    if needs.len() != slots.len() || needs.is_empty() || needs.len() > MAX {
        return None;
    }
    let mut edges = [0u16; MAX];
    for (i, need) in needs.iter().enumerate() {
        for (j, slot) in slots.iter().enumerate() {
            if compatible(need, slot) {
                edges[i] |= 1 << j;
            }
        }
    }
    fn assign(
        i: usize,
        edges: &[u16; MAX],
        owner: &mut [Option<usize>; MAX],
        seen: &mut u16,
    ) -> bool {
        while edges[i] & !*seen != 0 {
            let j = (edges[i] & !*seen).trailing_zeros() as usize;
            *seen |= 1 << j;
            if owner[j].is_none_or(|prev| assign(prev, edges, owner, seen)) {
                owner[j] = Some(i);
                return true;
            }
        }
        false
    }
    let mut owner = [None; MAX];
    for i in 0..needs.len() {
        if !assign(i, &edges, &mut owner, &mut 0) {
            return None;
        }
    }
    Some(owner.map(|i| i.map_or(0, |i| needs[i].count())))
}

impl Pattern {
    pub fn valid_size(&self) -> bool {
        match self {
            Self::Fixed(cells) => matches!(cells.len(), 4 | 9) && cells.iter().any(Option::is_some),
            Self::Any(needs) => (1..=MAX).contains(&needs.len()),
        }
    }
    fn size(&self) -> usize {
        match self {
            Self::Fixed(cells) => cells.len(),
            Self::Any(needs) => needs.len(),
        }
    }
    fn overlaps(&self, other: &Self, tags: &Tags) -> bool {
        let intersects = |a: &Ingredient, b: &Ingredient| a.intersects(b, tags);
        match (self, other) {
            (Self::Fixed(a), Self::Fixed(b)) => aligned(a, b, intersects).is_some(),
            (Self::Any(a), Self::Any(b)) => {
                pair(a, &b.iter().collect::<Vec<_>>(), intersects).is_some()
            }
            (Self::Any(a), Self::Fixed(b)) | (Self::Fixed(b), Self::Any(a)) => {
                pair(a, &b.iter().flatten().collect::<Vec<_>>(), intersects).is_some()
            }
        }
    }

    fn costs<const N: usize>(&self, grid: &[Slot; N], tags: &Tags) -> Option<[u16; N]> {
        let accepts = |need: &Ingredient, stack: &Stack| need.accepts(stack, tags);
        let costs = match self {
            Self::Fixed(shape) => aligned(shape, grid, accepts)?,
            Self::Any(needs) => {
                let slots: Vec<_> = grid.iter().flatten().collect();
                let costs = pair(needs, &slots, accepts)?;
                let mut used = costs.into_iter();
                return Some(std::array::from_fn(|i| {
                    if grid[i].is_some() {
                        used.next().unwrap()
                    } else {
                        0
                    }
                }));
            }
        };
        Some(std::array::from_fn(|i| costs[i]))
    }

    // Preserve the row stride when placing a 2×2 pattern on a 3×3 workbench.
    fn cells<const N: usize>(&self) -> [Option<&Ingredient>; N] {
        std::array::from_fn(|i| match self {
            Self::Fixed(shape) => {
                let (w, stride) = (side(shape.len()), side(N));
                let (x, y) = (i % stride, i / stride);
                if x < w && y < w {
                    shape[y * w + x].as_ref()
                } else {
                    None
                }
            }
            Self::Any(needs) => needs.get(i),
        })
    }
}

#[derive(serde::Serialize)]
pub struct BookEntry<'a> {
    id: &'a StableId,
    output: &'a Stack,
    inputs: Vec<Option<Choices<'a>>>,
    available: bool,
    category: &'static str,
}

#[derive(serde::Serialize)]
struct Choices<'a> {
    items: &'a [StableId],
    count: u16,
}

/// A scoped view of the validated recipe set. Only Workshop can choose the
/// dimensions and block binding. The session still owns live access checks.
pub struct Crafting<'a, const N: usize> {
    book: &'a Workshop,
    block: Option<&'a StableId>,
}

pub type Workbench<'a> = Crafting<'a, MAX>;

impl Workshop {
    pub fn workbench<'a>(&'a self, block: &'a StableId) -> Option<Workbench<'a>> {
        matches!(self.block_use(block)?.kind, UseKind::Crafting).then_some(Crafting {
            book: self,
            block: Some(block),
        })
    }

    fn personal(&self) -> Crafting<'_, 4> {
        Crafting {
            book: self,
            block: None,
        }
    }
    pub fn recipe_book(&self, grid: &Grid, bag: &[Slot]) -> Vec<BookEntry<'_>> {
        self.personal().recipe_book(grid, bag)
    }
    pub fn place_recipe(&self, id: &StableId, grid: &mut Grid, bag: &mut [Slot]) -> Option<()> {
        self.personal().place_recipe(id, grid, bag)
    }
    pub fn preview(&self, grid: &Grid) -> Option<&Stack> {
        self.personal().preview(grid)
    }
    pub fn craft(&self, grid: &mut Grid, bag: &mut [Slot]) -> bool {
        self.personal().craft(grid, bag)
    }
}

impl<'a, const N: usize> Crafting<'a, N> {
    fn recipes(&self) -> impl Iterator<Item = &'a Recipe> {
        self.book.recipes.iter().filter(|recipe| {
            recipe.pattern.size() <= N
                && recipe
                    .workbench
                    .as_ref()
                    .is_none_or(|block| self.block == Some(block))
        })
    }
    pub fn recipe_book(&self, grid: &[Slot; N], bag: &[Slot]) -> Vec<BookEntry<'a>> {
        self.recipes()
            .map(|r| {
                let item = self.book.item(r.output.item.as_str()).unwrap();
                BookEntry {
                    id: &r.id,
                    output: &r.output,
                    inputs: r
                        .pattern
                        .cells::<N>()
                        .into_iter()
                        .map(|cell| {
                            cell.map(|need| Choices {
                                items: need.members(&self.book.tags),
                                count: need.count(),
                            })
                        })
                        .collect(),
                    available: self.plan(r, grid, bag).is_some(),
                    category: if item.places.is_some() {
                        "building"
                    } else if item.durability.is_some() || self.book.equipment(&item.id).is_some() {
                        "equipment"
                    } else {
                        "misc"
                    },
                }
            })
            .collect()
    }
    pub fn place_recipe(
        &self,
        id: &StableId,
        grid: &mut [Slot; N],
        bag: &mut [Slot],
    ) -> Option<()> {
        let recipe = self.recipes().find(|r| &r.id == id)?;
        let (next, remaining) = self.plan(recipe, grid, bag)?;
        bag.clone_from_slice(&remaining);
        *grid = next;
        Some(())
    }
    fn find(&self, grid: &[Slot; N]) -> Option<(&'a Recipe, [u16; N])> {
        if !grid.iter().flatten().all(|s| self.book.valid(s)) {
            return None;
        }
        self.recipes()
            .find_map(|r| Some((r, r.pattern.costs(grid, &self.book.tags)?)))
    }
    pub fn preview(&self, grid: &[Slot; N]) -> Option<&'a Stack> {
        Some(&self.find(grid)?.0.output)
    }
    pub fn craft(&self, grid: &mut [Slot; N], bag: &mut [Slot]) -> bool {
        self.settle(grid, bag, None, false)
    }

    pub fn craft_to_cursor(
        &self,
        grid: &mut [Slot; N],
        bag: &mut [Slot],
        cursor: &mut Slot,
    ) -> bool {
        self.settle(grid, bag, Some(cursor), false)
    }

    pub fn craft_all(&self, grid: &mut [Slot; N], bag: &mut [Slot]) -> bool {
        self.settle(grid, bag, None, true)
    }

    // Recheck live inputs. Output and remainder are reserved together before
    // publishing any changes. Only a whole output may be added to the cursor.
    fn settle(
        &self,
        grid: &mut [Slot; N],
        bag: &mut [Slot],
        mut cursor: Option<&mut Slot>,
        all: bool,
    ) -> bool {
        let Some((recipe, costs)) = self.find(grid) else {
            return false;
        };
        if !bag
            .iter()
            .chain(cursor.as_deref())
            .flatten()
            .all(|s| self.book.valid(s))
        {
            return false;
        }
        let reserve = |copies: u16| {
            let mut next = bag.to_vec();
            let mut hand = cursor.as_deref().cloned().flatten();
            for (i, product) in std::iter::once(&recipe.output)
                .chain(&recipe.remainder)
                .enumerate()
            {
                let slots = if i == 0 && cursor.is_some() {
                    std::slice::from_mut(&mut hand)
                } else {
                    &mut next[..]
                };
                let limit = self.book.limit(&Some(product.clone()));
                let mut count = u32::from(product.count.get()) * u32::from(copies);
                for vacant in [false, true] {
                    for dest in slots.iter_mut().filter(|slot| slot.is_none() == vacant) {
                        if dest.as_ref().is_some_and(|s| !s.matches(product)) {
                            continue;
                        }
                        let current = dest.as_ref().map_or(0, |s| s.count.get());
                        let amount = count.min(u32::from(limit - current));
                        if amount > 0 {
                            let stack = dest.get_or_insert_with(|| product.clone());
                            stack.count = (current + amount as u16).try_into().ok()?;
                            count -= amount;
                        }
                        if count == 0 {
                            break;
                        }
                    }
                    if count == 0 {
                        break;
                    }
                }
                if count != 0 {
                    return None;
                }
            }
            Some((next, hand))
        };
        // A mod may have stacks up to u16::MAX. Bound bulk crafting to a
        // logarithmic number of reservations, not a loop per crafted item.
        let mut high = if all {
            grid.iter()
                .zip(costs)
                .filter_map(|(slot, n)| slot.as_ref()?.count.get().checked_div(n))
                .min()
                .unwrap_or(0)
        } else {
            1
        };
        let mut count = 0;
        let mut plan = None;
        while count < high {
            let n = count + (high - count).div_ceil(2);
            if let Some(next) = reserve(n) {
                count = n;
                plan = Some(next);
            } else {
                high = n - 1;
            }
        }
        let Some((next, hand)) = plan else {
            return false;
        };
        for (slot, n) in grid.iter_mut().zip(costs) {
            if n > 0 {
                take(slot, n * count);
            }
        }
        bag.clone_from_slice(&next);
        if let Some(dest) = cursor.take() {
            *dest = hand;
        }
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

    #[test]
    fn nine_overlapping_choices_check_each_pair_only_once() {
        let needs: Vec<Ingredient> = serde_json::from_value(serde_json::json!(vec![
            serde_json::json!({"item":"a:item:log","count":1});
            MAX
        ]))
        .unwrap();
        let mut permitted = [true; MAX];
        permitted[MAX - 1] = false;
        let slots = permitted.iter().collect::<Vec<_>>();
        let checks = std::cell::Cell::new(0);
        assert!(
            pair(&needs, &slots, |_, allowed| {
                checks.set(checks.get() + 1);
                *allowed
            })
            .is_none()
        );
        assert_eq!(checks.get(), MAX * MAX);
    }
}
