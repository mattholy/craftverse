use super::{Aabb, Error, Space, UNIT};
use crate::world::{Voxel, WorldError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Motion {
    pub body: Aabb,
    pub moved: [i32; 3],
    pub grounded: bool,
    pub stepped: bool,
}

impl Aabb {
    fn shifted(mut self, delta: [i32; 3]) -> Self {
        for (i, d) in delta.into_iter().enumerate() {
            self.min[i] += i128::from(d);
            self.max[i] += i128::from(d);
        }
        self
    }

    fn sweep_bounds(self, delta: [i32; 3]) -> Self {
        let end = self.shifted(delta);
        Self {
            min: std::array::from_fn(|i| self.min[i].min(end.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(end.max[i])),
        }
    }
}

// Exact time of impact. At a corner clip one component, then test the
// remaining slide again so adjacent coplanar blocks don't snag the body.
#[derive(Clone, Copy)]
struct Contact {
    gap: i128,
    speed: i128,
    axis: usize,
    planes: u8,
}
impl Contact {
    fn earlier(self, other: Self) -> bool {
        self.gap * other.speed < other.gap * self.speed
    }

    // Prefer an actual face to the adjacent block's edge at the same instant.
    // Otherwise sliding toward a lower-index tile can clip both horizontal axes.
    fn precedes(self, other: Self) -> bool {
        self.earlier(other) || (!other.earlier(self) && self.planes < other.planes)
    }
}

fn impact(body: Aabb, wall: Aabb, delta: [i32; 3]) -> Option<Contact> {
    let mut entry: Option<Contact> = None;
    let mut exit = Contact {
        gap: 1,
        speed: 1,
        axis: 0,
        planes: 1,
    };
    for i in [1, 0, 2] {
        let d = i128::from(delta[i]);
        if d == 0 {
            if body.max[i] <= wall.min[i] || body.min[i] >= wall.max[i] {
                return None;
            }
            continue;
        }
        let (near, far) = if d > 0 {
            (wall.min[i] - body.max[i], wall.max[i] - body.min[i])
        } else {
            (body.min[i] - wall.max[i], body.max[i] - wall.min[i])
        };
        let at = |gap| Contact {
            gap,
            speed: d.abs(),
            axis: i,
            planes: 1,
        };
        if near >= 0 {
            let candidate = at(near);
            match &mut entry {
                Some(t) if candidate.earlier(*t) => {}
                Some(t) if !t.earlier(candidate) => t.planes += 1,
                _ => entry = Some(candidate),
            }
        }
        if at(far).earlier(exit) {
            exit = at(far);
        }
    }
    entry.filter(|t| t.earlier(exit))
}

impl Space<'_> {
    fn slide(
        &self,
        mut body: Aabb,
        mut delta: [i32; 3],
        support: impl Fn(Voxel) -> bool,
    ) -> Result<Aabb, Error> {
        // Each contact eliminates at least one axis of remaining motion.
        for _ in 0..3 {
            if delta == [0; 3] {
                break;
            }
            let mut first = None;
            body.sweep_bounds(delta).visit(|b| {
                let mut consider = |_, wall| {
                    if let Some(hit) = impact(body, wall, delta)
                        && first.is_none_or(|old| hit.precedes(old))
                    {
                        first = Some(hit)
                    }
                };
                // One-way surfaces only catch a downward crossing from above.
                // Walking into the side or equipping gear while inside must not trap the actor.
                if delta[1] < 0
                    && body.min[1] >= (i128::from(b.0[1]) + 1) * super::SCALE
                    && let Ok(Some(v)) = self.world.get(b)
                    && support(v)
                {
                    let top = Aabb::new(b, [0, UNIT - 1, 0], [UNIT, 1, UNIT])?;
                    if let Some(hit) = impact(body, top, delta)
                        && hit.axis == 1
                    {
                        consider(b, top);
                    }
                }
                match self.obstacles(b, &mut consider) {
                    Ok(()) => (),
                    Err(WorldError::OutOfBounds(_) | WorldError::WrongPhase(..)) => {
                        consider(b, Aabb::new(b, [0; 3], [super::UNIT; 3])?)
                    }
                    Err(e) => return Err(Error::World(e)),
                }
                Ok(())
            })?;
            let Some(hit) = first else {
                return Ok(body.shifted(delta));
            };
            let advance = delta.map(|v| (i128::from(v) * hit.gap / hit.speed) as i32);
            body = body.shifted(advance);
            for i in 0..3 {
                delta[i] -= advance[i];
            }
            delta[hit.axis] = 0;
        }
        Ok(body)
    }

    fn grounded(&self, body: Aabb, support: impl Fn(Voxel) -> bool) -> Result<bool, Error> {
        Ok(self.slide(body, [0, -1, 0], support)? == body)
    }

    /// Sweep one tick of displacement. The caller supplies gravity and jump velocity.
    /// Unavailable terrain is a barrier. The starting volume must be loaded and clear.
    pub fn move_body(
        &self,
        body: Aabb,
        delta: [i32; 3],
        step_height: i32,
    ) -> Result<Motion, Error> {
        self.move_body_with_support(body, delta, step_height, |_| false)
    }

    /// Let an actor land on selected passable cells without changing the world or other actors.
    pub fn move_body_with_support(
        &self,
        body: Aabb,
        delta: [i32; 3],
        step_height: i32,
        support: impl Fn(Voxel) -> bool + Copy,
    ) -> Result<Motion, Error> {
        if !(0..=UNIT).contains(&step_height) {
            return Err(Error::InvalidBox);
        }
        if !self.overlaps(body)?.is_empty() {
            return Err(Error::Embedded);
        }
        let mut end = self.slide(body, delta, support)?;
        let [x, y, z] = delta;
        let progress = |a: Aabb| {
            (a.min[0] - body.min[0]) * i128::from(x) + (a.min[2] - body.min[2]) * i128::from(z)
        };
        let mut stepped = false;
        if step_height > 0
            && y <= 0
            && progress(end) < progress(body.shifted(delta))
            && self.grounded(body, support)?
        {
            let up = self.slide(body, [0, step_height, 0], support)?;
            let rise = (up.min[1] - body.min[1]) as i32;
            if rise > 0 {
                let across = self.slide(up, [x, 0, z], support)?;
                let down = self.slide(across, [0, y.saturating_sub(rise), 0], support)?;
                if progress(down) > progress(end) && self.grounded(down, support)? {
                    end = down;
                    stepped = true;
                }
            }
        }
        Ok(Motion {
            body: end,
            moved: std::array::from_fn(|i| (end.min[i] - body.min[i]) as i32),
            grounded: self.grounded(end, support)?,
            stepped,
        })
    }
}
