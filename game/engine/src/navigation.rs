//! Bounded A* for grounded actors. Every edge uses the character sweep.
use crate::{
    coords::Block,
    physics::{Aabb, Error, Space, UNIT},
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, VecDeque},
};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Step {
    Move(Aabb),
    Arrived,
    Unreachable,
    BudgetExhausted,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Plan {
    pub step: Step,
    pub expanded: usize,
    pub replanned: bool,
}

const DIRECTIONS: [[i32; 3]; 4] = [[-UNIT, 0, 0], [UNIT, 0, 0], [0, 0, -UNIT], [0, 0, UNIT]];

pub struct Navigator {
    goal: Block,
    step_height: i32,
    expected: Option<Aabb>,
    route: VecDeque<([i32; 3], Aabb)>,
}

impl Navigator {
    /// The destination is the cell containing the lower corner of the body.
    pub fn new(goal: Block, step_height: i32) -> Self {
        Self {
            goal,
            step_height,
            expected: None,
            route: VecDeque::new(),
        }
    }

    fn edge(&self, space: &Space<'_>, body: Aabb, delta: [i32; 3]) -> Result<Option<Aabb>, Error> {
        let mut movement = space.move_body(body, delta, self.step_height)?;
        if movement.moved[0] != delta[0] || movement.moved[2] != delta[2] {
            return Ok(None);
        }
        if !movement.grounded && self.step_height > 0 {
            movement = space.move_body(movement.body, [0, -self.step_height, 0], 0)?;
        }
        Ok(movement.grounded.then_some(movement.body))
    }

    /// Validate the upcoming edge against live terrain even when the route is cached.
    pub fn next(&mut self, space: &Space<'_>, start: Aabb, budget: usize) -> Result<Plan, Error> {
        if !space.move_body(start, [0; 3], self.step_height)?.grounded {
            self.route.clear();
            return Ok(Plan {
                step: Step::Unreachable,
                expanded: 0,
                replanned: false,
            });
        }
        if start.origin().0 == self.goal {
            self.route.clear();
            return Ok(Plan {
                step: Step::Arrived,
                expanded: 0,
                replanned: false,
            });
        }
        if self.expected == Some(start)
            && let Some(&(delta, dest)) = self.route.front()
            && self.edge(space, start, delta)? == Some(dest)
        {
            return Ok(self.take_step(0, false));
        }
        self.route.clear();
        let estimate = |b: Aabb| {
            let [x, _, z] = b.origin().0.0;
            u128::from(x.abs_diff(self.goal.0[0])) + u128::from(z.abs_diff(self.goal.0[2]))
        };
        let mut frontier = BinaryHeap::from([Reverse((estimate(start), 0usize, start))]);
        let mut costs = BTreeMap::from([(start, 0)]);
        let mut parents = BTreeMap::new();
        let mut expanded = 0;
        while let Some(Reverse((_, cost, here))) = frontier.pop() {
            if costs[&here] != cost {
                continue;
            }
            if here.origin().0 == self.goal {
                let mut node = here;
                while node != start {
                    let (prev, delta) = parents[&node];
                    self.route.push_front((delta, node));
                    node = prev;
                }
                return Ok(self.take_step(expanded, true));
            }
            if expanded >= budget {
                return Ok(Plan {
                    step: Step::BudgetExhausted,
                    expanded,
                    replanned: true,
                });
            }
            expanded += 1;
            for delta in DIRECTIONS {
                let Some(dest) = self.edge(space, here, delta)? else {
                    continue;
                };
                let next = cost + 1;
                if costs.get(&dest).is_some_and(|&old| old <= next) {
                    continue;
                }
                parents.insert(dest, (here, delta));
                costs.insert(dest, next);
                frontier.push(Reverse((estimate(dest) + next as u128, next, dest)));
            }
        }
        Ok(Plan {
            step: Step::Unreachable,
            expanded,
            replanned: true,
        })
    }

    fn take_step(&mut self, expanded: usize, replanned: bool) -> Plan {
        let (_, dest) = self.route.pop_front().expect("nonempty path");
        self.expected = Some(dest);
        Plan {
            step: Step::Move(dest),
            expanded,
            replanned,
        }
    }
}
