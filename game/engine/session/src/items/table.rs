//! Only the unpaid ingredients and the carried stack are durable. A restored
//! table is a pending refund, never permission to keep using the old block.
use super::*;
use craftverse_engine::crafting::Workbench;

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Table {
    pub slots: [Slot; 9],
    pub cursor: Slot,
}
impl Table {
    pub fn empty(&self) -> bool {
        self.cursor.is_none() && self.slots.iter().all(Option::is_none)
    }
    fn owned(&mut self) -> impl Iterator<Item = &mut Slot> {
        std::iter::once(&mut self.cursor).chain(&mut self.slots)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TableRequest {
    pub revision: u32,
    action: Action,
}

impl Items {
    pub(crate) fn at_table(
        &self,
        rules: &Rules,
        bench: &Workbench<'_>,
        request: TableRequest,
    ) -> Option<Self> {
        let mut next = self.clone();
        next.backpack.resize(rules.capacity, None);
        let table = &mut next.workshop.table;
        match request.action {
            Action::Recipe(id) => bench.place_recipe(&id, &mut table.slots, &mut next.backpack)?,
            Action::Craft => bench
                .craft_to_cursor(&mut table.slots, &mut next.backpack, &mut table.cursor)
                .then_some(())?,
            Action::CraftAll => bench
                .craft_all(&mut table.slots, &mut next.backpack)
                .then_some(())?,
            Action::Quick(from) => {
                let mut source = next
                    .gesture_slot(rules, &mut Surface::Workbench, from)?
                    .take();
                let limit = rules.catalog.limit(&source);
                let target = match from {
                    (Group::Grid, _) => &mut next.backpack[..],
                    (Group::Backpack, 0..9) => next.backpack.get_mut(9..)?,
                    (Group::Backpack, _) => &mut next.backpack[..9],
                    _ => return None,
                };
                deposit(&mut source, target, limit).then_some(())?;
                *next.gesture_slot(rules, &mut Surface::Workbench, from)? = source;
            }
            other => next.gesture(rules, other, Surface::Workbench)?,
        }
        next.valid(rules).then_some(next)
    }

    // Only the cursor is held for the actor. Do not copy a container into the
    // refundable workbench grid, even transiently during close or reconnect.
    pub(crate) fn at_storage(
        &self,
        rules: &Rules,
        cargo: &[Slot],
        request: TableRequest,
    ) -> Option<(Self, Vec<Slot>)> {
        let mut next = self.clone();
        next.backpack.resize(rules.capacity, None);
        let mut cargo = cargo.to_vec();
        match request.action {
            Action::Quick((Group::Backpack, i)) => {
                let source = next.backpack.get_mut(i)?;
                deposit(source, &mut cargo, rules.catalog.limit(source)).then_some(())?;
            }
            Action::Quick((Group::Grid, i)) => {
                let source = cargo.get_mut(i)?;
                let limit = rules.catalog.limit(source);
                next.receive(source, limit)?;
            }
            other => next.gesture(rules, other, Surface::Storage(&mut cargo))?,
        }
        (next.valid(rules) && cargo.iter().flatten().all(|s| rules.catalog.valid(s)))
            .then_some((next, cargo))
    }

    fn receive(&mut self, source: &mut Slot, limit: u16) -> Option<()> {
        // The container menu traverses player slots backwards: last
        // hotbar slot first, then the bottom right of the main grid.
        let n = self.backpack.len().min(9);
        let (bar, main) = self.backpack.split_at_mut(n);
        let mut moved = false;
        for empty in [false, true] {
            for slot in bar.iter_mut().rev().chain(main.iter_mut().rev()) {
                if slot.is_none() == empty {
                    moved |= transfer(source, slot, limit, limit, false);
                }
                if source.is_none() {
                    break;
                }
            }
        }
        moved.then_some(())
    }

    pub(crate) fn at_machine(
        &self,
        rules: &Rules,
        proc: Processor<'_>,
        machine: &Machine,
        request: TableRequest,
        roll: impl FnMut() -> u8,
    ) -> Option<(Self, Machine)> {
        let mut next = self.clone();
        next.backpack.resize(rules.capacity, None);
        let mut m = machine.clone();
        let limit = rules.catalog.limit(&m.output);
        match request.action {
            Action::Click {
                slot: (Group::Output, 0),
                right,
            } => {
                let count = m.output.as_ref()?.count.get();
                let amount = if right { count.div_ceil(2) } else { count };
                transfer(
                    &mut m.output,
                    &mut next.workshop.table.cursor,
                    amount,
                    limit,
                    false,
                )
                .then_some(())?;
            }
            Action::Hotbar {
                from: (Group::Output, 0),
                index,
            } if index < 9 => {
                transfer(
                    &mut m.output,
                    next.backpack.get_mut(index)?,
                    limit,
                    limit,
                    false,
                )
                .then_some(())?;
            }
            Action::Quick((Group::Output, 0)) => next.receive(&mut m.output, limit)?,
            Action::Quick((Group::Grid, i)) => {
                let from = m.slots.get_mut(i)?;
                next.receive(from, rules.catalog.limit(from))?;
            }
            Action::Quick((Group::Backpack, i)) => {
                let from = next.backpack.get_mut(i)?;
                let stack = from.as_ref()?;
                let slot = (0..m.slots.len()).find(|&j| proc.accepts(j, stack))?;
                let limit = rules.catalog.limit(from).min(proc.slot_limit(slot));
                transfer(from, &mut m.slots[slot], limit, limit, false).then_some(())?;
            }
            other => next.gesture(rules, other, Surface::Storage(&mut m.slots))?,
        }
        proc.changed(machine, &mut m);
        if machine.output != m.output {
            let xp = proc.take_experience(&mut m, roll);
            if let Some(state) = &mut next.workshop.life {
                state
                    .gain_amount(rules, &mut next.backpack, xp)
                    .then_some(())?;
            }
        }
        (next.valid(rules) && proc.valid(&m)).then_some((next, m))
    }

    pub(super) fn return_table(&mut self, rules: &Rules) -> bool {
        if self.workshop.table.empty() {
            return false;
        }
        self.backpack.resize(rules.capacity, None);
        let mut changed = false;
        for slot in self.workshop.table.owned().filter(|s| s.is_some()) {
            changed |= deposit(slot, &mut self.backpack, rules.catalog.limit(slot));
        }
        changed
    }
}

impl Play {
    // Consume each successfully settled slot exactly once. The dimension
    // queue can fill, or the player can be outside a valid drop location.
    pub(crate) fn return_table(&mut self) -> bool {
        let mut changed = self.items.return_table(&self.rules);
        if self.items.workshop.table.empty() || self.input.world.is_none() {
            return changed;
        }
        let feet = self.actor.body.origin().0;
        if !self.bounds.contains(feet) || !self.loaded.contains(&feet.into()) {
            return changed;
        }
        changed |= self.sim.return_drops(
            &self.instance,
            feet,
            self.items.workshop.table.owned(),
            self.game.climate.is_some(),
        );
        changed
    }

    pub(crate) fn close_panel(&mut self) {
        self.input.panel = None;
        self.return_table();
    }

    pub(crate) fn cancel_input(&mut self) {
        self.input.cancel();
        self.return_table();
    }
}
