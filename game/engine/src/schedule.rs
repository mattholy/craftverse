//! Per-dimension fixed-tick event queue. No wall clock or background tasks.
use crate::{coords::Block, world::Commit};
use std::{
    collections::{BTreeMap, VecDeque},
    num::NonZeroUsize,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event<T> {
    Message(T),
    Neighbor { source: Block, target: Block },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    Full,
    TickOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub tick: u64,
    pub processed: usize,
    /// Due now, deferred by the processing budget.
    pub backlog: usize,
    /// Includes future timers.
    pub pending: usize,
}

pub struct Scheduler<T> {
    tick: u64,
    budget: NonZeroUsize,
    capacity: usize,
    ready: VecDeque<Event<T>>,
    timers: BTreeMap<u64, VecDeque<Event<T>>>,
    pending: usize,
}

/// Handlers may append work but cannot recursively advance the clock.
pub struct Sender<'a, T>(&'a mut Scheduler<T>);

impl<T> Scheduler<T> {
    pub fn new(budget: NonZeroUsize, capacity: usize) -> Self {
        Self {
            tick: 0,
            budget,
            capacity,
            ready: VecDeque::new(),
            timers: BTreeMap::new(),
            pending: 0,
        }
    }
    pub fn sender(&mut self) -> Sender<'_, T> {
        Sender(self)
    }

    /// Execute the next tick, starting at zero. Older due work precedes new timers.
    pub fn step(
        &mut self,
        mut handle: impl FnMut(Event<T>, &mut Sender<'_, T>),
    ) -> Result<Report, ScheduleError> {
        let next = self
            .tick
            .checked_add(1)
            .ok_or(ScheduleError::TickOverflow)?;
        let mut processed = 0;
        while processed < self.budget.get() {
            let Some(event) = self.ready.pop_front() else {
                break;
            };
            self.pending -= 1;
            processed += 1;
            handle(event, &mut self.sender());
        }
        let report = Report {
            tick: self.tick,
            processed,
            backlog: self.ready.len(),
            pending: self.pending,
        };
        self.tick = next;
        if let Some(mut due) = self.timers.remove(&next) {
            self.ready.append(&mut due);
        }
        Ok(report)
    }
}

impl<T> Sender<'_, T> {
    pub(crate) fn tick(&self) -> u64 {
        self.0.tick
    }

    /// Preflight every timer before publishing any part of this outbox.
    pub(crate) fn timers(&mut self, batch: Vec<(u64, T)>) -> Result<(), ScheduleError> {
        let queue = &mut self.0;
        if batch.len() > queue.capacity - queue.pending {
            return Err(ScheduleError::Full);
        }
        if batch
            .iter()
            .any(|(delay, _)| queue.tick.checked_add(*delay).is_none())
        {
            return Err(ScheduleError::TickOverflow);
        }
        for (delay, message) in batch {
            self.send(delay, Event::Message(message))?;
        }
        Ok(())
    }

    pub fn send(&mut self, delay: u64, event: Event<T>) -> Result<(), ScheduleError> {
        let queue = &mut self.0;
        let due = queue
            .tick
            .checked_add(delay)
            .ok_or(ScheduleError::TickOverflow)?;
        if queue.pending == queue.capacity {
            return Err(ScheduleError::Full);
        }
        if delay == 0 {
            queue.ready.push_back(event);
        } else {
            queue.timers.entry(due).or_default().push_back(event);
        }
        queue.pending += 1;
        Ok(())
    }

    /// Queue the six directed notifications for each changed cell, in block
    /// then axis/sign order. On capacity failure none of the batch is queued.
    pub fn neighbors(&mut self, commit: &Commit) -> Result<usize, ScheduleError> {
        let queue = &mut self.0;
        let mut batch = Vec::new();
        for &source in commit.changes.keys() {
            for axis in 0..3 {
                for sign in [-1, 1] {
                    let mut target = source;
                    if let Some(v) = source.0[axis].checked_add(sign) {
                        if batch.len() == queue.capacity - queue.pending {
                            return Err(ScheduleError::Full);
                        }
                        target.0[axis] = v;
                        batch.push(Event::Neighbor { source, target });
                    }
                }
            }
        }
        let count = batch.len();
        queue.ready.extend(batch);
        queue.pending += count;
        Ok(count)
    }
}
