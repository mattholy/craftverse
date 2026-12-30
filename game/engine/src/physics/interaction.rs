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
                if hit.normal == [0; 3]
                    || (0..3).any(|i| hit.block.0[i].checked_add(hit.normal[i]) != Some(b.0[i]))
                {
                    return Err(Rejection::WrongTarget);
                }
                if world.get(b).map_err(read_error)?.is_some() {
                    return Err(Rejection::Occupied);
                }
                if shapes
                    .shape(v)
                    .bounds(b)
                    .is_some_and(|bounds| self.body.intersects(bounds))
                {
                    return Err(Rejection::Overlap);
                }
                (b, Some(v))
            }
        };
        world.edit([edit]).map_err(read_error)
    }
}
