//! Fixed-step processing. The input and fuel remain in their slots until
//! the same tick that publishes a complete output.
use crate::{
    inventory::{Slot, Stack, take, transfer},
    registry::StableId,
};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Process {
    input: StableId,
    fuel: Vec<StableId>,
    output: Stack,
    pub ticks: NonZeroU16,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub slots: [Slot; 2],
    pub output: Slot,
    pub elapsed: u16,
}

impl Machine {
    pub fn valid(&self, rule: &Process, limit: u16) -> bool {
        let [input, fuel] = &self.slots;
        self.elapsed < rule.ticks.get()
            && (self.elapsed == 0 || self.loaded())
            && self
                .slots
                .iter()
                .flatten()
                .all(|s| s.count.get() <= limit && s.durability.is_none())
            && input.as_ref().is_none_or(|s| s.item == rule.input)
            && fuel.as_ref().is_none_or(|s| rule.fuel.contains(&s.item))
            && self
                .output
                .as_ref()
                .is_none_or(|s| s.matches(&rule.output) && s.count.get() <= limit)
    }
    pub fn loaded(&self) -> bool {
        self.slots.iter().all(Option::is_some)
    }
    pub fn full(&self, rule: &Process, limit: u16) -> bool {
        let occupied = self.output.as_ref().map_or(0, |s| s.count.get());
        limit.saturating_sub(occupied) < rule.output.count.get()
    }
    pub fn step(&mut self, rule: &Process, limit: u16) -> bool {
        if !self.loaded() || self.full(rule, limit) || !self.valid(rule, limit) {
            return false;
        }
        self.elapsed += 1;
        if self.elapsed == rule.ticks.get() {
            transfer(
                &mut Some(rule.output.clone()),
                &mut self.output,
                limit,
                limit,
                false,
            );
            for slot in &mut self.slots {
                take(slot, 1);
            }
            self.elapsed = 0;
        }
        true
    }
}
