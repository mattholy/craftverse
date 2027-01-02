//! Personal inventory is checkpointed with the player. UI selection never owns a stack.
use super::*;
use craftverse_engine::{
    inventory::{Slot, Stack, deposit, take, transfer},
    processing::{Machine, Processor},
    workshop::{UseKind, Workshop as Catalog, vitals::Growth},
};
use serde::{Deserialize, Serialize};

mod table;
pub(super) use table::TableRequest;

pub(super) struct Rules {
    pub life: Option<craftverse_engine::workshop::vitals::Life>,
    paused_life: Option<craftverse_engine::workshop::vitals::Life>,
    pub(super) catalog: Catalog,
    pub(super) station: StableId,
    pub(super) portable: bool,
    creative: bool,
    pub(super) capacity: usize,
}
impl Rules {
    pub(super) fn open(catalog: Catalog, id: &str, creative: bool) -> Option<(Self, Items)> {
        let start = catalog.start(id)?;
        let station = start.station.clone();
        let portable = start.portable_storage.unwrap_or(true);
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
        let paused_life = if creative { start.life.clone() } else { None };
        let rules = Self {
            paused_life,
            catalog,
            station,
            portable,
            creative,
            capacity,
            life,
        };
        items.workshop.life = life::State::new(&rules);
        Some((rules, items))
    }
    pub(super) fn growth(&self) -> Option<&Growth> {
        self.life.as_ref()?.growth.as_ref()
    }
    pub(super) fn reward_threshold(&self) -> Option<u16> {
        match self.growth()? {
            Growth::Reward { threshold, .. } => Some(threshold.get()),
            Growth::Experience => None,
        }
    }
    // Storage is a world device even for packages with no signal network.
    pub(super) fn paired(&self, id: &StableId) -> bool {
        matches!(
            self.catalog.block_use(id).map(|b| &b.kind),
            Some(UseKind::Storage { paired: true, .. })
        )
    }
    pub(super) fn storage_size(&self, id: &StableId) -> Option<usize> {
        match self.catalog.block_use(id)?.kind {
            UseKind::Storage { slots, .. } => Some(slots),
            _ => None,
        }
    }
    pub(super) fn fuel_station(&self, id: &StableId) -> Option<&StableId> {
        let UseKind::Processing { station } = &self.catalog.block_use(id)?.kind else {
            return None;
        };
        self.catalog
            .processor(station.as_str())?
            .fueled()
            .then_some(station)
    }

    pub(super) fn world_device(&self, id: &StableId) -> bool {
        self.storage_size(id).is_some() || self.fuel_station(id).is_some()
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
        ..Default::default()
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
    // While creative, keep survival equipment and progression inaccessible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) paused_life: Option<life::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<life::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cursor: Slot,
    #[serde(default, skip_serializing_if = "table::Table::empty")]
    pub(super) table: table::Table,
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
            paused_life: None,
            life: None,
            cursor: None,
            table: Default::default(),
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
    Armor,
    Offhand,
    Chest,
    Grid,
    Kiln,
    Output,
}
type Address = (Group, usize);

// An address is scoped to the current view. The player's personal, workbench
// and world grids must never be addressable through each other's requests.
enum Surface<'a> {
    Inventory,
    Workbench,
    Storage(&'a mut [Slot]),
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum Action {
    Click {
        slot: Address,
        right: bool,
    },
    Spread {
        slots: Vec<Address>,
        #[serde(default)]
        fill: bool,
        right: bool,
    },
    Gather,
    Clone(Address),
    Palette(StableId),
    Consolidate,
    Hotbar {
        from: Address,
        index: usize,
    },
    Throw {
        from: Option<Address>,
        one: bool,
    },
    Settle(Option<Address>),
    Close(Option<Address>),
    Offhand(Address),
    Eatheld,
    Equipheld,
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
    ClearGrid,
    Recipe(StableId),
    Craft,
    #[serde(rename = "craft_all")]
    CraftAll,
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
            for slot in self.backpack.iter_mut().chain([
                &mut old.head,
                &mut old.gear,
                &mut old.legs,
                &mut old.feet,
                &mut old.offhand,
            ]) {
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
        for (dest, src) in next.armor_mut().into_iter().zip(old.armor_mut()) {
            *dest = src.take();
        }
        next.offhand = old.offhand.take();
        self.workshop.life = Some(next);
        Some(())
    }

    fn valid(&self, rules: &Rules) -> bool {
        if let Some(state) = &self.workshop.paused_life
            && !rules
                .paused_life
                .as_ref()
                .is_some_and(|spec| state.valid(rules, spec))
        {
            return false;
        }
        match (&self.workshop.life, &rules.life) {
            (Some(state), Some(spec)) if state.valid(rules, spec) => (),
            (None, None) => (),
            _ => return false,
        }
        (rules.portable
            || (self.workshop.chest.iter().all(Option::is_none)
                && self.workshop.kiln.slots.iter().all(Option::is_none)
                && self.workshop.kiln.output.is_none()
                && self.workshop.kiln.remaining == 0
                && self.workshop.kiln.recipes_used.is_empty()))
            && rules.processor().valid(&self.workshop.kiln)
            && self.backpack.len() <= rules.capacity
            && self.workshop.ground.len() <= 256
            && self.workshop.ground.iter().all(|d| {
                d.position.iter().all(|n| n.unsigned_abs() < 1 << 30)
                    && rules.catalog.valid(&d.stack)
            })
            && self
                .backpack
                .iter()
                .chain([&self.workshop.cursor, &self.workshop.table.cursor])
                .chain(&self.workshop.table.slots)
                .chain(&self.workshop.chest)
                .chain(&self.workshop.grid)
                .flatten()
                .all(|s| rules.catalog.valid(s))
    }
    fn slot(&mut self, rules: &Rules, (group, i): Address) -> Option<&mut Slot> {
        if !rules.portable && matches!(group, Group::Chest | Group::Kiln) {
            return None;
        }
        match group {
            Group::Backpack => self.backpack.get_mut(i),
            Group::Chest => self.workshop.chest.get_mut(i),
            Group::Kiln => self.workshop.kiln.slots.get_mut(i),
            Group::Grid => self.workshop.grid.get_mut(i),
            Group::Armor => self.workshop.life.as_mut()?.armor_mut().into_iter().nth(i),
            Group::Offhand if i == 0 => Some(&mut self.workshop.life.as_mut()?.offhand),
            Group::Offhand | Group::Output => None,
        }
    }

    fn hand(&mut self, table: bool) -> &mut Slot {
        if table {
            &mut self.workshop.table.cursor
        } else {
            &mut self.workshop.cursor
        }
    }

    fn gesture_slot<'a>(
        &'a mut self,
        rules: &Rules,
        surface: &'a mut Surface<'_>,
        addr: Address,
    ) -> Option<&'a mut Slot> {
        match (surface, addr) {
            (Surface::Inventory, _) => self.slot(rules, addr),
            (_, (Group::Backpack, i)) => self.backpack.get_mut(i),
            (Surface::Workbench, (Group::Grid, i)) => self.workshop.table.slots.get_mut(i),
            (Surface::Storage(slots), (Group::Grid, i)) => slots.get_mut(i),
            _ => None,
        }
    }

    fn gesture(&mut self, rules: &Rules, action: Action, mut surface: Surface<'_>) -> Option<()> {
        let panel = !matches!(surface, Surface::Inventory);
        let book = &rules.catalog;
        match action {
            Action::Click { slot, right } => {
                let mut hand = self.hand(panel).take();
                let target = self.gesture_slot(rules, &mut surface, slot)?;
                if let Some(held) = &hand {
                    let limit = book.limit(&hand);
                    if target.as_ref().is_some_and(|t| !t.matches(held)) {
                        std::mem::swap(target, &mut hand);
                    } else {
                        transfer(
                            &mut hand,
                            target,
                            if right { 1 } else { limit },
                            limit,
                            false,
                        )
                        .then_some(())?;
                    }
                } else if let Some(s) = target {
                    let n = s.count.get();
                    hand = take(target, if right { n.div_ceil(2) } else { n });
                }
                *self.hand(panel) = hand;
            }
            Action::Spread { slots, right, fill } => {
                if fill && (panel || !rules.creative) {
                    return None;
                }
                let mut hand = self.hand(panel).take();
                let stack = hand.as_ref()?;
                let count = usize::from(stack.count.get());
                let limit = book.limit(&hand);
                let max_targets = match &surface {
                    Surface::Storage(cargo) => rules.capacity + cargo.len(),
                    _ => 276,
                };
                if slots.is_empty() || slots.len() > max_targets {
                    return None;
                }
                // Check even the trailing addresses when supply runs out early.
                for &addr in &slots {
                    self.gesture_slot(rules, &mut surface, addr)?;
                }
                let mut valid = Vec::new();
                for addr in slots {
                    let slot = self.gesture_slot(rules, &mut surface, addr)?;
                    if !valid.contains(&addr)
                        && slot
                            .as_ref()
                            .is_none_or(|t| t.matches(stack) && t.count.get() < limit)
                    {
                        valid.push(addr);
                        if !fill && valid.len() == count {
                            break;
                        }
                    }
                }
                let each = count.checked_div(valid.len())? as u16;
                for addr in valid {
                    if fill {
                        let mut copy = hand.clone()?;
                        copy.count = limit.try_into().ok()?;
                        *self.gesture_slot(rules, &mut surface, addr)? = Some(copy);
                        continue;
                    }
                    transfer(
                        &mut hand,
                        self.gesture_slot(rules, &mut surface, addr)?,
                        if right { 1 } else { each },
                        limit,
                        false,
                    );
                }
                *self.hand(panel) = hand;
            }
            Action::Gather => {
                let mut hand = self.hand(panel).take();
                let limit = book.limit(&hand);
                let bar_size = self.backpack.len().min(9);
                let (bar, main) = self.backpack.split_at_mut(bar_size);
                let w = &mut self.workshop;
                let extra: &mut [Slot] = match surface {
                    Surface::Inventory => &mut w.grid,
                    Surface::Workbench => &mut w.table.slots,
                    Surface::Storage(slots) => slots,
                };
                let chest: &mut [Slot] = if panel { &mut [] } else { &mut w.chest };
                for slot in main.iter_mut().chain(bar).chain(extra).chain(chest) {
                    transfer(slot, &mut hand, limit, limit, false);
                    if hand.as_ref()?.count.get() == limit {
                        break;
                    }
                }
                *self.hand(panel) = hand;
            }
            Action::Hotbar { from, index } => {
                (index < 9).then_some(())?;
                if let (Group::Backpack, source) = from {
                    // A hotbar key over its own slot must leave the stack intact.
                    self.backpack.get(source.max(index))?;
                    self.backpack.swap(source, index);
                } else {
                    let mut held = self.gesture_slot(rules, &mut surface, from)?.take();
                    std::mem::swap(&mut held, self.backpack.get_mut(index)?);
                    *self.gesture_slot(rules, &mut surface, from)? = held;
                }
            }
            _ => return None,
        }
        Some(())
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
            Action::Click { .. }
            | Action::Spread { .. }
            | Action::Gather
            | Action::Hotbar { .. } => self.gesture(rules, action, Surface::Inventory)?,
            Action::CraftAll => return None,
            Action::Clone(addr) => {
                rules.creative.then_some(())?;
                let mut stack = self.slot(rules, addr)?.clone();
                let max = book.limit(&stack);
                stack.as_mut()?.count = max.try_into().ok()?;
                self.workshop.cursor = stack;
            }
            Action::Palette(id) => {
                rules.creative.then_some(())?;
                let def = book.item(id.as_str())?;
                def.places.as_ref()?;
                self.workshop.cursor = Some(Stack {
                    item: id,
                    count: def.limit,
                    durability: def.durability.map(|d| d.get()),
                });
            }
            Action::Consolidate => {
                let stack = self.workshop.cursor.as_ref()?;
                let limit = book.limit(&self.workshop.cursor);
                if rules.portable {
                    for source in self
                        .backpack
                        .iter_mut()
                        .filter(|s| s.as_ref().is_some_and(|v| v.matches(stack)))
                    {
                        deposit(source, &mut self.workshop.chest, limit);
                    }
                } else {
                    let n = self.backpack.len().min(9);
                    let (bar, main) = self.backpack.split_at_mut(n);
                    for i in 1..main.len() {
                        let (prev, rest) = main.split_at_mut(i);
                        if rest[0].as_ref().is_some_and(|v| v.matches(stack)) {
                            deposit(&mut rest[0], prev, limit);
                        }
                    }
                    for source in bar
                        .iter_mut()
                        .filter(|s| s.as_ref().is_some_and(|v| v.matches(stack)))
                    {
                        deposit(source, main, limit);
                    }
                }
            }
            Action::Offhand(from) => {
                let mut source = self.slot(rules, from)?.take();
                std::mem::swap(&mut source, &mut self.workshop.life.as_mut()?.offhand);
                *self.slot(rules, from)? = source;
            }
            Action::Close(origin) => {
                self.workshop.life.as_ref()?;
                self.apply(Action::Settle(origin), feet, instance, rules)?;
                for slot in &mut self.workshop.grid {
                    let limit = book.limit(slot);
                    deposit(slot, &mut self.backpack, limit);
                    if let Some(stack) = slot.take() {
                        if self.workshop.ground.len() >= 256 {
                            return None;
                        }
                        self.workshop.ground.push(Drop {
                            instance: instance.cloned(),
                            position: feet,
                            stack,
                        });
                    }
                }
            }
            Action::Settle(origin) => {
                let mut hand = self.workshop.cursor.take();
                let limit = book.limit(&hand);
                if let Some(addr) = origin {
                    let fits = match addr {
                        (Group::Armor, i) => hand
                            .as_ref()
                            .and_then(|s| book.equipment(&s.item))
                            .is_some_and(|e| e.slot as usize == i),
                        _ => true,
                    };
                    let target = self.slot(rules, addr)?;
                    if fits {
                        transfer(&mut hand, target, limit, limit, false);
                    }
                }
                deposit(&mut hand, &mut self.backpack, limit);
                if let Some(stack) = hand {
                    if self.workshop.ground.len() >= 256 {
                        return None;
                    }
                    self.workshop.ground.push(Drop {
                        instance: instance.cloned(),
                        position: feet,
                        stack,
                    });
                }
            }
            Action::Eatheld => self
                .workshop
                .life
                .as_mut()?
                .eat(rules, &mut self.workshop.cursor)?,
            Action::Equipheld => self
                .workshop
                .life
                .as_mut()?
                .equip(rules, &mut self.workshop.cursor)?,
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
                rules.portable.then_some(())?;
                let limit = book.limit(&self.workshop.kiln.output);
                deposit(&mut self.workshop.kiln.output, &mut self.backpack, limit).then_some(())?;
            }
            Action::ClearGrid => {
                for slot in &mut self.workshop.grid {
                    deposit(slot, &mut self.backpack, book.limit(slot));
                    if slot.is_some() {
                        return None;
                    }
                }
            }
            Action::Recipe(id) => {
                book.place_recipe(&id, &mut self.workshop.grid, &mut self.backpack)?;
            }
            Action::Craft => {
                book.craft(&mut self.workshop.grid, &mut self.backpack)
                    .then_some(())?;
            }
            Action::Move { from, to, one } => {
                if from == to {
                    return None;
                }
                let mut source = self.slot(rules, from)?.take();
                let dest = self.slot(rules, to)?;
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
                *self.slot(rules, from)? = source;
            }
            Action::Quick(from) => {
                let mut source = self.slot(rules, from)?.take();
                if matches!(from, (Group::Backpack, _))
                    && !rules.portable
                    && let Some(gear) = source.as_ref().and_then(|s| book.equipment(&s.item))
                    && let Some(state) = self.workshop.life.as_mut()
                    && state.armor()[gear.slot as usize].is_none()
                {
                    state.equip(rules, &mut source)?;
                    return self.valid(rules).then_some(());
                }
                let target: &mut [Slot] = match from {
                    (Group::Backpack, _) if rules.portable => &mut self.workshop.chest,
                    (Group::Backpack, 0..9) => self.backpack.get_mut(9..)?,
                    (Group::Backpack, _) => &mut self.backpack[..9],
                    _ => &mut self.backpack,
                };
                let limit = book.limit(&source);
                deposit(&mut source, target, limit).then_some(())?;
                *self.slot(rules, from)? = source;
            }
            Action::Drop(from) => {
                return self.apply(
                    Action::Throw {
                        from: Some(from),
                        one: false,
                    },
                    feet,
                    instance,
                    rules,
                );
            }
            Action::Throw { from, one } => {
                if self.workshop.ground.len() >= 256 {
                    return None;
                }
                let source = if let Some(addr) = from {
                    self.slot(rules, addr)?
                } else {
                    &mut self.workshop.cursor
                };
                let stack = if one {
                    take(source, 1)?
                } else {
                    source.take()?
                };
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
        if let Some(state) = self.workshop.life.as_mut() {
            state.clamp(rules);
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
        // Restore order varies by host. Never spawn overflow before the
        // actor position, world journal and dimension have been restored.
        self.items.return_table(&self.rules);
        true
    }
    pub fn items(&self) -> String {
        serde_json::to_string(&self.items).unwrap()
    }
    pub fn portable_storage(&self) -> bool {
        self.rules.portable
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
        let held = &view.workshop.cursor;
        let output = self.rules.catalog.preview(&view.workshop.grid);
        serde_json::json!({
            "cursorLimit":self.rules.catalog.limit(held),
            "armorSlot":held.as_ref().and_then(|s|self.rules.catalog.equipment(&s.item)).map(|e|e.slot as usize),
            "canEat":held.as_ref().is_some_and(|s|self.rules.catalog.food(&s.item).is_some()),
            "canEquip":held.as_ref().is_some_and(|s|self.rules.catalog.equipment(&s.item).is_some()),
            "growth":self.rules.reward_threshold(),
            "experienceOnly":matches!(self.rules.growth(), Some(Growth::Experience)),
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
        if !self.permit().use_items || self.epoch == 0 || self.dead() {
            return false;
        }
        let Ok(action) = serde_json::from_str(json) else {
            return false;
        };
        if self.input.panel.is_some() {
            // The personal inventory never gets to act on a workbench view.
            return false;
        }
        let mut next = self.items.clone();
        next.backpack
            .resize(next.backpack.len().max(self.rules.capacity), None);
        let collect = matches!(action, Action::Collect);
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
        if collect {
            let roll = self.experience_roll(self.actor.body.origin().0);
            let xp = self
                .rules
                .processor()
                .take_experience(&mut next.workshop.kiln, roll);
            if let Some(state) = &mut next.workshop.life
                && !state.gain_amount(&self.rules, &mut next.backpack, xp)
            {
                return false;
            }
        }
        self.input.cancel();
        self.items = next;
        true
    }
}

impl Play {
    pub(super) fn recipe_book(&self) -> String {
        let mut bag = self.items.backpack.clone();
        bag.resize(self.rules.capacity, None);
        serde_json::to_string(
            &self
                .rules
                .catalog
                .recipe_book(&self.items.workshop.grid, &bag),
        )
        .unwrap()
    }
    pub(super) fn loot(&mut self, position: [i64; 3], drops: [Option<Stack>; 2]) -> Option<()> {
        let ground = &mut self.items.workshop.ground;
        if ground.len() + drops.iter().flatten().count() > 256 {
            return None;
        }
        ground.extend(drops.into_iter().flatten().map(|stack| Drop {
            instance: (self.instance != self.start_id).then(|| self.instance.clone()),
            position,
            stack,
        }));
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_mode_checkpoints_keep_equipment_and_reject_hardcore() {
        fn switch(from: &mut Play, to: &mut Play) {
            let raw = from.command(from.epoch(), r#""alternate_mode_checkpoint""#);
            let mut next: serde_json::Value = serde_json::from_str(&raw).unwrap();
            assert!(to.restore_player(next["body"].take().as_str().unwrap()));
            next.as_object_mut().unwrap().remove("body");
            assert!(to.restore_items(&next.to_string()));
        }
        let mut survival = Play::new(42, false);
        let mut creative = Play::new(42, true);
        survival.items.backpack = vec![stack("stone", 5)];
        assert!(survival.inventory_action(r#"{"offhand":["backpack",0]}"#));
        let before = survival.items();
        switch(&mut survival, &mut creative);
        assert_eq!(survival.items(), before);
        assert!(creative.items.workshop.life.is_none());
        let paused = creative.items();
        assert!(!survival.restore_items(&paused));
        assert!(!creative.restore_items(&paused.replace("craftverse:item:stone", "foo:item:bad")));
        assert!(creative.restore_items(&paused));
        creative.flying = true;
        switch(&mut creative, &mut survival);
        assert!(!survival.flying);
        assert_eq!(survival.items(), before);
        survival.mode = modes::Mode::Hardcore;
        assert!(survival.alternate_mode_checkpoint().is_none());
    }
    #[test]
    fn book_fills_from_grid_and_split_stacks_without_creating_missing_materials() {
        let mut p = Play::new(42, false);
        let cmd = r#"{"recipe":"craftverse:recipe:crafting_table"}"#;
        p.items.backpack = vec![stack("oak_planks", 1), stack("crimson_planks", 1)];
        p.items.workshop.grid[3] = stack("crimson_planks", 1);
        let before = p.items();
        assert!(!p.inventory_action(cmd));
        assert!(!p.inventory_action(r#"{"recipe":"missing:recipe:table"}"#));
        assert_eq!(p.items(), before);
        p.items.backpack.push(stack("crimson_planks", 1));
        assert!(p.inventory_action(cmd));
        assert!(p.items.backpack.iter().all(Option::is_none));
        assert!(p.items.workshop.grid.iter().all(Option::is_some));
        assert!(p.inventory_action(r#""craft""#));
        assert_eq!(p.items.backpack[0], stack("crafting_table", 1));
        assert!(!p.inventory_action(r#""craft""#));
    }

    #[test]
    fn survival_offhand_and_grid_conserve_stacks_across_close_and_reload() {
        let mut p = Play::new(42, false);
        p.items.backpack = vec![stack("stone", 5)];
        assert!(p.inventory_action(r#"{"offhand":["backpack",0]}"#));
        let save = p.items();
        let mut p = Play::new(42, false);
        assert!(p.restore_items(&save));
        assert_eq!(
            p.items.workshop.life.as_ref().unwrap().offhand,
            stack("stone", 5)
        );
        for bad in [
            r#"{"offhand":["armor",0]}"#,
            r#"{"quick":["offhand",1]}"#,
            r#"{"move":{"from":["offhand",0],"to":["armor",1],"one":true}}"#,
        ] {
            assert!(!p.inventory_action(bad));
            assert_eq!(p.items(), save);
        }
        assert!(p.inventory_action(r#"{"offhand":["grid",0]}"#));
        assert!(p.inventory_action(r#"{"click":{"slot":["grid",0],"right":true}}"#));
        assert!(p.inventory_action(r#"{"close":["grid",0]}"#));
        assert!(p.items.workshop.grid.iter().all(Option::is_none));
        assert!(p.items.workshop.cursor.is_none());
        assert_eq!(p.items.backpack[0], stack("stone", 5));
    }

    #[test]
    fn independent_recipe_book_rechecks_input_and_returns_remainder() {
        let pack = ecology::tests::selection();
        let mut p = Play::open(42, false, &pack.to_string()).unwrap();
        p.items.backpack = serde_json::from_str(
            r#"[{"item":"shoal:item:salt","count":1},{"item":"shoal:item:salt","count":2}]"#,
        )
        .unwrap();
        let epoch = p.epoch();
        let book: serde_json::Value =
            serde_json::from_str(&p.command(epoch, r#""recipe_book""#)).unwrap();
        assert_eq!(book[0]["id"], "shoal:recipe:pack");
        assert_eq!(book[0]["available"], true);
        let recipe = r#"{"recipe":"shoal:recipe:pack"}"#;
        assert_eq!(p.command(0, recipe), "stale");
        assert_eq!(p.command(epoch, recipe), "ok");
        assert_eq!(p.command(epoch, r#""craft""#), "ok");
        let after = p.items();
        assert!(after.contains("shoal:item:salt_brick") && after.contains("shoal:item:wrap"));
        assert_eq!(p.command(epoch, recipe), "rejected");
        assert_eq!(p.items(), after);
    }

    #[test]
    fn standalone_equipment_only_fits_its_declared_slot() {
        let mut pack = ecology::tests::selection();
        let file = &mut pack["packages"][0]["files"]["data/workshop.json"];
        let mut data: serde_json::Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
        data["equipment"][0]["slot"] = serde_json::json!("head");
        *file = serde_json::json!(data.to_string());
        let open = || Play::open(42, false, &pack.to_string()).unwrap();
        let mut p = open();
        let tool = p.items.backpack[0].clone();
        assert!(tool.is_some());
        assert!(!p.inventory_action(r#"{"hotbar":{"from":["armor",1],"index":0}}"#));
        assert!(p.inventory_action(r#"{"hotbar":{"from":["armor",0],"index":0}}"#));
        let saved = p.items();
        let mut q = open();
        assert!(q.restore_items(&saved));
        assert_eq!(q.items.workshop.life.as_ref().unwrap().head, tool);
        assert!(q.inventory_action(r#"{"quick":["armor",0]}"#));
        assert_eq!(q.items.backpack[0], tool);
    }

    #[test]
    fn cursor_halves_swaps_distributes_and_conserves() {
        let mut p = Play::new(42, true);
        let click = |p: &mut Play, i, right| {
            p.inventory_action(
                &serde_json::json!({"click":{"slot":["backpack",i],"right":right}}).to_string(),
            )
        };
        assert!(click(&mut p, 0, true));
        assert!(click(&mut p, 9, true));
        assert_eq!(p.items.workshop.cursor, stack("spruce_log", 5));
        let saved = p.items();
        assert!(!p.inventory_action(
            r#"{"spread":{"slots":[["backpack",9],["chest",0]],"right":false}}"#
        ));
        assert_eq!(p.items(), saved);
        assert!(p.inventory_action(
            r#"{"spread":{"slots":[["backpack",9],["backpack",10],["backpack",9]],"right":false}}"#
        ));
        assert_eq!(p.items.workshop.cursor, stack("spruce_log", 1));
        assert!(click(&mut p, 1, true));
        assert_eq!(p.items.workshop.cursor, stack("stone", 8));
        assert!(click(&mut p, 1, false));
        assert!(p.inventory_action(r#""gather""#));
        assert_eq!(p.items.workshop.cursor, stack("spruce_log", 12));
        assert!(p.inventory_action(r#"{"settle":["backpack",0]}"#));
        assert_eq!(p.items.backpack[0], stack("spruce_log", 12));
        assert!(click(&mut p, 10, false));
        assert!(p.restore_items(&saved));
        assert_eq!(p.items(), saved);
        let mut q = Play::new(42, false);
        q.items.backpack = vec![stack("stone", 5)];
        assert!(!q.inventory_action(r#"{"clone":["backpack",0]}"#));
        assert!(click(&mut q, 0, true));
        assert_eq!(q.items.workshop.cursor, stack("stone", 3));
        let fill =
            r#"{"spread":{"slots":[["backpack",9],["backpack",10]],"right":false,"fill":true}}"#;
        let palette = r#"{"palette":"craftverse:item:stone"}"#;
        let state = q.items();
        assert!(!q.inventory_action(fill));
        assert!(!q.inventory_action(palette));
        assert_eq!(state, q.items());
        assert!(p.inventory_action(palette));
        assert!(p.inventory_action(fill));
        assert_eq!(p.items.backpack[9], stack("spruce_log", 1));
        assert_eq!(p.items.backpack[10], p.items.workshop.cursor);
        assert!(!p.inventory_action(r#"{"palette":"missing:item:item"}"#));
    }
    #[test]
    fn inventory_without_personal_storage_rejects_hidden_transfers() {
        let mut p = Play::new(42, true);
        assert!(!p.portable_storage());
        let original = p.items();
        for group in ["chest", "kiln"] {
            let action =
                serde_json::json!({"move":{"from":["backpack",2],"to":[group,0],"one":true}});
            assert!(!p.inventory_action(&action.to_string()));
        }
        assert_eq!(original, p.items());
        let mut corrupt: serde_json::Value = serde_json::from_str(&original).unwrap();
        corrupt["workshop"]["chest"][0] = corrupt["backpack"][0].clone();
        assert!(!p.restore_items(&corrupt.to_string()));
        assert!(p.inventory_action(r#"{"quick":["backpack",0]}"#));
        assert_eq!(p.items.backpack[9], stack("spruce_log", 12));
        assert!(p.inventory_action(r#"{"quick":["backpack",9]}"#));
        assert_eq!(p.items.backpack[0], stack("spruce_log", 12));
    }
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
            item: format!("craftverse:item:{name}").try_into().unwrap(),
            count: n.try_into().unwrap(),
            durability: None,
        })
    }
    #[test]
    fn fixed_shape_consumes_one_per_slot_and_rejects_the_old_pocket_pick() {
        let (book, _) = craftverse_content::default_workshop();
        for wood in ["spruce_planks", "bamboo_planks"] {
            let mut grid = [stack("oak_planks", 3), None, stack(wood, 1), None];
            let mut bag = [None];
            assert!(book.craft(&mut grid, &mut bag));
            assert_eq!(bag[0], stack("stick", 4));
            assert_eq!(grid, [stack("oak_planks", 2), None, None, None]);
        }
        for mut grid in [
            [stack("stone", 2), None, stack("spruce_log", 1), None],
            [stack("stone", 2), None, stack("spruce_planks", 1), None],
            [stack("stone", 2), stack("spruce_log", 1), None, None],
            [stack("stone", 2), None, stack("oak_leaves", 1), None],
            [stack("stone", 1), None, stack("spruce_log", 1), None],
            [
                stack("stone", 2),
                None,
                stack("spruce_log", 1),
                stack("dirt", 1),
            ],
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
            grid[a] = stack("dirt", 1);
            grid[b] = stack("oak_leaves", 1);
            let before = grid.clone();
            let mut bag = [None];
            assert!(!book.craft(&mut grid, &mut bag));
            assert_eq!(grid, before);
            grid[a] = stack("dirt", 2);
            assert!(book.craft(&mut grid, &mut bag));
            assert_eq!(bag, [stack("grass_block", 2)]);
            assert!(grid.iter().all(Option::is_none));
            for soil in ["dirt", "grass_block"] {
                grid[a] = stack("dirt", 1);
                grid[b] = stack(soil, 1);
                let mut seeds = [None];
                assert!(book.craft(&mut grid, &mut seeds));
                assert_eq!(seeds, [stack("wheat_seeds", 3)]);
                assert!(grid.iter().all(Option::is_none));
            }
        }
    }
    #[test]
    fn output_and_returned_jar_must_both_fit() {
        let (book, _) = craftverse_content::default_workshop();
        let mut grid = [None, stack("resin", 2), None, stack("spruce_planks", 1)];
        let before = grid.clone();
        let mut bag = [stack("glowstone", 63)];
        assert!(!book.craft(&mut grid, &mut bag));
        assert_eq!(bag, [stack("glowstone", 63)]);
        assert_eq!(grid, before);
        let mut bag = [None, None];
        assert!(book.craft(&mut grid, &mut bag));
        assert_eq!(bag, [stack("glowstone", 1), stack("jar", 1)]);
        assert_eq!(grid, [None, stack("resin", 1), None, None]);
        assert!(!book.craft(&mut grid, &mut bag));
        let mut grid = [None, None, None, stack("spruce_log", 1)];
        let mut full = [stack("spruce_planks", 63)];
        assert!(!book.craft(&mut grid, &mut full));
        assert_eq!(full, [stack("spruce_planks", 63)]);
        assert_eq!(grid[3], stack("spruce_log", 1));
    }
    #[test]
    fn kiln_reload_continues_on_the_exact_step_and_full_output_spends_nothing() {
        let mut p = legacy::p10(true);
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
        let mut next = legacy::p10(true);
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
            saved.replace("craftverse:item:brick", "craftverse:item:soil"),
            saved.replace("craftverse:item:plank", "craftverse:item:rock"),
        ] {
            assert!(!next.restore_items(&invalid));
        }
    }

    #[test]
    fn independent_press_runs_through_personal_actions_and_save_restore() {
        let create = || {
            macro_rules! source {
                ($path:literal) => {
                    include_str!(concat!(
                        "../../../../tests/fixtures/packs/salt-coast/",
                        $path
                    ))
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
            let p = Play::open(42, false, &selection.to_string()).unwrap();
            assert_eq!(p.instance(), "coast:world:inlet");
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
        assert_eq!(
            bag[1].as_ref().unwrap().item.as_str(),
            "coast:item:salt_brick"
        );
        assert_eq!(bag[1].as_ref().unwrap().count.get(), 2);
        assert_eq!(bag[0].as_ref().unwrap().item.as_str(), "coast:item:wrap");
        let mut default = Play::new(42, false);
        assert!(!default.restore_items(&q.items()));
    }
}
