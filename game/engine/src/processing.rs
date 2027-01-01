//! A workstation type is frozen by its world. Each instance owns its own progress.
use crate::{
    crafting::Ingredient,
    inventory::{Slot, Stack, take, transfer},
    registry::StableId,
    workshop::Workshop,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, num::NonZeroU16};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Process {
    pub id: StableId,
    pub station: StableId,
    pub inputs: Vec<Ingredient>,
    pub output: Stack,
    pub ticks: NonZeroU16,
    #[serde(default, rename = "experienceHundredths")]
    pub experience_hundredths: u16,
}

pub struct Station {
    pub id: StableId,
    pub slots: Vec<NonZeroU16>,
    pub output: NonZeroU16,
    pub(crate) fuels: BTreeMap<StableId, NonZeroU16>,
    pub(crate) rules: BTreeMap<StableId, Process>,
}

fn is_zero(value: &u16) -> bool {
    *value == 0
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub slots: Vec<Slot>,
    pub output: Slot,
    pub elapsed: u16,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub remaining: u16,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub duration: u16,
    #[serde(
        default,
        rename = "recipesUsed",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub recipes_used: BTreeMap<StableId, u32>,
}

impl Station {
    pub fn create(&self) -> Machine {
        Machine {
            slots: vec![None; self.slots.len()],
            ..Machine::default()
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
    pub fn fueled(&self) -> bool {
        !self.station.fuels.is_empty()
    }
    pub fn slot_limit(&self, index: usize) -> u16 {
        self.station.slots.get(index).map_or(0, |c| c.get())
    }
    /// Automatic insertion only. Manual input may hold a valid but unusable stack.
    pub fn accepts(&self, index: usize, stack: &Stack) -> bool {
        if !self.rules.valid(stack) {
            return false;
        }
        if self.fueled() && index == 1 {
            return self.station.fuels.contains_key(&stack.item);
        }
        self.station.rules.values().any(|r| {
            r.inputs
                .get(index)
                .is_some_and(|need| need.members(&self.rules.tags).contains(&stack.item))
        })
    }
    fn matches(&self, rule: &Process, m: &Machine) -> bool {
        rule.inputs.iter().zip(&m.slots).all(|(need, slot)| {
            slot.as_ref()
                .is_none_or(|s| need.members(&self.rules.tags).contains(&s.item))
        })
    }
    fn current(&self, m: &Machine) -> Option<&Process> {
        self.station.rules.values().find(|rule| {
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
                || !self.station.rules.values().any(|p| out.matches(&p.output)))
        {
            return false;
        }
        if m.remaining > m.duration
            || (m.remaining == 0) != (m.duration == 0)
            || (m.duration != 0 && !self.station.fuels.values().any(|t| t.get() == m.duration))
            || m.recipes_used.len() > self.station.rules.len()
            || m.recipes_used.iter().any(|(id, count)| {
                *count == 0
                    || self
                        .station
                        .rules
                        .get(id)
                        .is_none_or(|r| r.experience_hundredths == 0)
            })
            || (self.fueled()
                && m.slots[1]
                    .as_ref()
                    .is_some_and(|s| !self.station.fuels.contains_key(&s.item)))
        {
            return false;
        }
        if m.elapsed > 0 {
            return self
                .current(m)
                .is_some_and(|rule| m.elapsed < rule.ticks.get() && !self.blocked(m, rule));
        }
        self.fueled()
            || m.slots.iter().all(Option::is_none)
            || self.station.rules.values().any(|r| self.matches(r, m))
    }
    /// Roll each recipe's fractional reward independently in stable ID order.
    /// Automated extraction leaves these counts untouched until a player collects.
    pub fn take_experience(&self, m: &mut Machine, mut roll: impl FnMut() -> u8) -> u32 {
        if !self.valid(m) {
            return 0;
        }
        let mut award = 0u32;
        for (id, &count) in &m.recipes_used {
            let rate = self.station.rules[id].experience_hundredths;
            let total = u64::from(rate) * u64::from(count);
            let mut points = total / 100;
            let fraction = total % 100;
            if fraction != 0 {
                let draw = roll();
                if draw >= 100 {
                    return 0;
                }
                points += u64::from(u64::from(draw) < fraction);
            }
            award = award.saturating_add(u32::try_from(points).unwrap_or(u32::MAX));
        }
        m.recipes_used.clear();
        award
    }
    pub fn changed(&self, old: &Machine, next: &mut Machine) {
        let replaced = self.fueled()
            && matches!((old.slots.first(), next.slots.first()),
                (Some(Some(a)), Some(Some(b))) if !a.matches(b));
        if replaced || self.current(old).map(|r| &r.id) != self.current(next).map(|r| &r.id) {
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
                .values()
                .filter(|r| self.matches(r, m))
                .all(|r| self.blocked(m, r))
    }
    pub fn step(&self, m: &mut Machine) -> bool {
        if !self.valid(m) {
            return false;
        }
        let work = self.current(m).filter(|r| !self.blocked(m, r));
        if self.fueled() {
            if m.remaining == 0 && work.is_some() {
                // Ignite and spend the first step together. Remaining heat belongs to the
                // machine and survives changes to either slot, even when idle or blocked.
                let fuel = &mut m.slots[1];
                if let Some(stack) = fuel {
                    m.duration = self.station.fuels[&stack.item].get();
                    m.remaining = m.duration;
                    take(fuel, 1);
                }
            }
            if m.remaining == 0 {
                let changed = m.elapsed != 0;
                m.elapsed = m.elapsed.saturating_sub(2);
                return changed;
            }
            m.remaining -= 1;
            if m.remaining == 0 {
                m.duration = 0;
            }
        }
        let Some(rule) = work else {
            return self.fueled();
        };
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
            if rule.experience_hundredths != 0 {
                let count = m.recipes_used.entry(rule.id.clone()).or_default();
                *count = count.saturating_add(1);
            }
            m.elapsed = 0;
        }
        true
    }
}

#[cfg(test)]
mod tests;
