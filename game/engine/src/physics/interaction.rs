use super::{Aabb, Error, SCALE, Shapes, Space};
use crate::{
    Camera,
    coords::Block,
    world::{Commit, Voxel, World},
};

/// Host-owned state, independent of the requested edit.
pub struct Actor {
    pub body: Aabb,
    pub eye_height: i32,
    pub reach: f64,
}

pub enum Action {
    Dig(Block),
    /// Break an aimed support and leave a non-colliding medium in the same edit.
    DigLeaving(Block, Voxel),
    Place(Block, Voxel),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Rejection {
    InvalidActor,
    Miss,
    WrongTarget,
    Occupied,
    Overlap,
    Query(Error),
}

impl Actor {
    pub fn camera(&self) -> Result<Camera, Rejection> {
        let Aabb { min, max } = self.body;
        let eye = min[1] + i128::from(self.eye_height);
        if eye < min[1] || eye >= max[1] {
            return Err(Rejection::InvalidActor);
        }
        let center = |i: usize| (min[i] + max[i]).div_euclid(2);
        let origin = [center(0), eye, center(2)];
        Camera::new(
            Block(origin.map(|n| n.div_euclid(SCALE) as i64)),
            origin.map(|n| n.rem_euclid(SCALE) as f64 / SCALE as f64),
        )
        .ok_or(Rejection::InvalidActor)
    }

    /// The host resolves inventory and palette before supplying a placement voxel.
    pub fn interact(
        &self,
        world: &mut World,
        shapes: &Shapes,
        direction: [f64; 3],
        action: Action,
    ) -> Result<Commit, Rejection> {
        self.interact_linked(world, shapes, direction, action, None)
    }
    /// The host may pair one adjacent cell with a checked interaction.
    pub fn interact_linked(
        &self,
        world: &mut World,
        shapes: &Shapes,
        direction: [f64; 3],
        action: Action,
        link: Option<(Block, Option<Voxel>)>,
    ) -> Result<Commit, Rejection> {
        self.interact_chain(world, shapes, direction, action, link.as_slice())
    }

    /// A dig may also retire the four wall attachments and either a top
    /// attachment or both halves of a supported pair. Placement links one cell.
    pub fn interact_chain(
        &self,
        world: &mut World,
        shapes: &Shapes,
        direction: [f64; 3],
        action: Action,
        links: &[(Block, Option<Voxel>)],
    ) -> Result<Commit, Rejection> {
        self.interact_revising(world, shapes, direction, action, links, None)
    }

    /// One horizontal neighbour and the support below a placement can change together.
    /// Each rewrite must match its expected old voxel and be distinct from the links.
    pub fn interact_revising(
        &self,
        world: &mut World,
        shapes: &Shapes,
        direction: [f64; 3],
        action: Action,
        links: &[(Block, Option<Voxel>)],
        rewrites: impl IntoIterator<Item = (Block, Voxel, Voxel)>,
    ) -> Result<Commit, Rejection> {
        let space = Space { world, shapes };
        if !space
            .overlaps(self.body)
            .map_err(Rejection::Query)?
            .is_empty()
        {
            return Err(Rejection::InvalidActor);
        }
        let hit = space
            .raycast(self.camera()?, direction, self.reach)
            .map_err(Rejection::Query)?
            .ok_or(Rejection::Miss)?;
        let read_error = |e| Rejection::Query(Error::World(e));
        let placing = matches!(action, Action::Place(..));
        let edit = match action {
            Action::Dig(b) if b == hit.block => (b, None),
            Action::DigLeaving(b, v)
                if b == hit.block && shapes.shape(v) == super::Shape::Empty =>
            {
                (b, Some(v))
            }
            Action::Dig(_) | Action::DigLeaving(..) => return Err(Rejection::WrongTarget),
            Action::Place(b, v) => {
                let merge = b == hit.block
                    && world
                        .get(b)
                        .map_err(read_error)?
                        .is_some_and(|old| shapes.merges(old, v, hit.normal[1]));
                if !merge
                    && (hit.normal == [0; 3]
                        || (0..3)
                            .any(|i| hit.block.0[i].checked_add(hit.normal[i]) != Some(b.0[i])))
                {
                    return Err(Rejection::WrongTarget);
                }
                if !merge
                    && let Some(old) = world.get(b).map_err(read_error)?
                    && !shapes.completes_half(old, v)
                {
                    return Err(Rejection::Occupied);
                }
                (b, Some(v))
            }
        };
        if links.len() > if placing { 1 } else { 6 } {
            return Err(Rejection::WrongTarget);
        }
        for (i, &(b, v)) in links.iter().enumerate() {
            let adjacent =
                b.0.into_iter()
                    .zip(edit.0.0)
                    .map(|(a, b)| u128::from(a.abs_diff(b)))
                    .sum::<u128>()
                    == 1;
            let [x, y, z] = edit.0.0;
            let upper = !placing
                && b.0[0] == x
                && b.0[2] == z
                && y.checked_add(2) == Some(b.0[1])
                && links[..i].iter().any(|(at, _)| at.0 == [x, y + 1, z]);
            if !(adjacent || upper)
                || v.is_some() != placing
                || links[..i].iter().any(|(at, _)| *at == b)
            {
                return Err(Rejection::WrongTarget);
            }
            if world.get(b).map_err(read_error)?.is_some() == v.is_some() {
                return Err(Rejection::Occupied);
            }
        }
        let mut horizontal = None;
        let mut support = None;
        let [x, y, z] = edit.0.0;
        for (at, old, new) in rewrites {
            let [i, j, k] = at.0;
            let slot = if j == y && i.abs_diff(x).saturating_add(k.abs_diff(z)) == 1 {
                &mut horizontal
            } else if placing && i == x && k == z && y.checked_sub(1) == Some(j) {
                &mut support
            } else {
                return Err(Rejection::WrongTarget);
            };
            if slot.is_some()
                || links.iter().any(|(b, _)| *b == at)
                || world.get(at).map_err(read_error)? != Some(old)
            {
                return Err(Rejection::WrongTarget);
            }
            *slot = Some((at, Some(new)));
        }
        let updates = links.iter().copied().chain(horizontal).chain(support);
        // A changed neighbour can extend a fence rail or turn a stair under the actor.
        let after = |p| {
            if p == edit.0 {
                edit.1
            } else if let Some((_, cell)) = updates.clone().find(|(at, _)| *at == p) {
                cell
            } else {
                world.get(p).ok().flatten()
            }
        };
        for (b, _) in std::iter::once(edit).chain(updates.clone()) {
            let [x, y, z] = b.0;
            for [dx, _, dz] in std::iter::once([0; 3]).chain(super::model::SIDES) {
                let (Some(x), Some(z)) = (x.checked_add(dx), z.checked_add(dz)) else {
                    continue;
                };
                let at = Block([x, y, z]);
                if let Some(v) = after(at)
                    && shapes
                        .resolve(at, v, true, after)
                        .bounds(at)
                        .any(|a| self.body.intersects(a))
                {
                    return Err(Rejection::Overlap);
                }
            }
        }
        world
            .edit(std::iter::once(edit).chain(updates))
            .map_err(read_error)
    }
}
