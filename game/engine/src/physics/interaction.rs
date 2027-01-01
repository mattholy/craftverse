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

    /// The trusted host may retire a supported pair with its base. Extra
    /// cells must form a contiguous chain, never an arbitrary edit list.
    pub fn interact_chain(
        &self,
        world: &mut World,
        shapes: &Shapes,
        direction: [f64; 3],
        action: Action,
        links: &[(Block, Option<Voxel>)],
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
        let edit = match action {
            Action::Dig(b) if b == hit.block => (b, None),
            Action::Dig(_) => return Err(Rejection::WrongTarget),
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
        if links.len() > 2 || (links.len() == 2 && edit.1.is_some()) {
            return Err(Rejection::WrongTarget);
        }
        let mut previous = edit.0;
        for &(b, v) in links {
            if b.0
                .into_iter()
                .zip(previous.0)
                .map(|(a, b)| a.abs_diff(b) as u128)
                .sum::<u128>()
                != 1
                || b == edit.0
                || v.is_some() != edit.1.is_some()
            {
                return Err(Rejection::WrongTarget);
            }
            previous = b;
            if world.get(b).map_err(read_error)?.is_some() == v.is_some() {
                return Err(Rejection::Occupied);
            }
        }
        // A changed neighbour can extend a fence rail or turn a stair under the actor.
        let after = |p| {
            if p == edit.0 {
                edit.1
            } else if let Some(&(_, cell)) = links.iter().find(|(at, _)| *at == p) {
                cell
            } else {
                world.get(p).ok().flatten()
            }
        };
        for (b, _) in std::iter::once(edit).chain(links.iter().copied()) {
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
            .edit(std::iter::once(edit).chain(links.iter().copied()))
            .map_err(read_error)
    }
}
