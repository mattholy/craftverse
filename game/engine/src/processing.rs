//! A workstation type is frozen by its world. Each instance owns its own progress.
use crate::{
    crafting::Ingredient,
    inventory::{Slot, Stack, take, transfer},
    registry::StableId,
    workshop::Workshop,
};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Process {
    pub id: StableId,
    pub station: StableId,
    pub inputs: Vec<Ingredient>,
    pub output: Stack,
    pub ticks: NonZeroU16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Station {
    pub id: StableId,
    pub slots: Vec<NonZeroU16>,
    pub output: NonZeroU16,
    #[serde(skip)]
    pub(crate) rules: Vec<Process>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub slots: Vec<Slot>,
    pub output: Slot,
    pub elapsed: u16,
}

impl Station {
    pub fn create(&self) -> Machine {
        Machine {
            slots: vec![None; self.slots.len()],
            output: None,
            elapsed: 0,
        }
    }
}

impl Workshop {
    pub fn processor(&self, id: &str) -> Option<Processor<'_>> {
        Some(Processor {
            rules: self,
            station: self.station(id)?,
        })
    }
}
pub struct Processor<'a> {
    rules: &'a Workshop,
    station: &'a Station,
}
impl Processor<'_> {
    fn matches(&self, rule: &Process, m: &Machine) -> bool {
        rule.inputs.iter().zip(&m.slots).all(|(need, slot)| {
            slot.as_ref()
                .is_none_or(|s| need.members(&self.rules.tags).contains(&s.item))
        })
    }
    fn current(&self, m: &Machine) -> Option<&Process> {
        self.station.rules.iter().find(|rule| {
            rule.inputs.iter().zip(&m.slots).all(|(need, slot)| {
                slot.as_ref()
                    .is_some_and(|s| need.accepts(s, &self.rules.tags))
            })
        })
    }
    pub fn valid(&self, m: &Machine) -> bool {
        if m.slots.len() != self.station.slots.len()
            || !m.slots.iter().zip(&self.station.slots).all(|(s, c)| {
                s.as_ref()
                    .is_none_or(|s| s.count <= *c && self.rules.valid(s))
            })
        {
            return false;
        }
        if let Some(out) = &m.output
            && (!self.rules.valid(out)
                || out.count > self.station.output
                || !self.station.rules.iter().any(|p| out.matches(&p.output)))
        {
            return false;
        }
        if m.elapsed > 0 {
            return self
                .current(m)
                .is_some_and(|rule| m.elapsed < rule.ticks.get() && !self.blocked(m, rule));
        }
        m.slots.iter().all(Option::is_none) || self.station.rules.iter().any(|r| self.matches(r, m))
    }
    pub fn changed(&self, old: &Machine, next: &mut Machine) {
        if self.current(old).map(|r| &r.id) != self.current(next).map(|r| &r.id) {
            next.elapsed = 0;
        }
    }
    pub fn progress(&self, m: &Machine) -> u32 {
        self.current(m)
            .map_or(0, |p| u32::from(m.elapsed) * 100 / u32::from(p.ticks.get()))
    }
    fn capacity(&self, rule: &Process) -> u16 {
        self.station
            .output
            .min(self.rules.item(rule.output.item.as_str()).unwrap().limit)
            .get()
    }
    fn blocked(&self, m: &Machine, rule: &Process) -> bool {
        m.output.as_ref().is_some_and(|out| {
            !out.matches(&rule.output)
                || self.capacity(rule).saturating_sub(out.count.get()) < rule.output.count.get()
        })
    }
    pub fn full(&self, m: &Machine) -> bool {
        m.output.is_some()
            && self
                .station
                .rules
                .iter()
                .filter(|r| self.matches(r, m))
                .all(|r| self.blocked(m, r))
    }
    pub fn step(&self, m: &mut Machine) -> bool {
        if !self.valid(m) {
            return false;
        }
        let Some(rule) = self.current(m) else {
            return false;
        };
        if self.blocked(m, rule) {
            return false;
        }
        m.elapsed += 1;
        if m.elapsed == rule.ticks.get() {
            let limit = self.capacity(rule);
            transfer(
                &mut Some(rule.output.clone()),
                &mut m.output,
                limit,
                limit,
                false,
            );
            for (slot, need) in m.slots.iter_mut().zip(&rule.inputs) {
                take(slot, need.count());
            }
            m.elapsed = 0;
        }
        true
    }
}
