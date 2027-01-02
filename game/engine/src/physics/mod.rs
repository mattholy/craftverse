//! Fixed-point voxel collision. Shape bindings belong to the world's palette.
use crate::{
    coords::Block,
    registry::RuntimeId,
    world::{Voxel, World, WorldError},
};
use std::collections::BTreeMap;

pub const UNIT: i32 = 1024;
const SCALE: i128 = UNIT as i128;
const MAX_CELLS: i128 = 65536;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    InvalidBox,
    Embedded,
    TooLarge,
    World(WorldError),
}

mod forces;
pub use forces::{Forces, Velocity};
mod model;
pub use model::{Part, Parts, Shape, Shapes};

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub struct Aabb {
    min: [i128; 3],
    max: [i128; 3],
}

impl Aabb {
    /// Half-open bounds. Offset of the lower corner and extent are in 1/1024 blocks.
    pub fn new(anchor: Block, offset: [i32; 3], size: [i32; 3]) -> Result<Self, Error> {
        if size.iter().any(|&n| n <= 0) {
            return Err(Error::InvalidBox);
        }
        let min = std::array::from_fn(|i| i128::from(anchor.0[i]) * SCALE + i128::from(offset[i]));
        let max = std::array::from_fn(|i| min[i] + i128::from(size[i]));
        let result = Self { min, max };
        result.range()?;
        Ok(result)
    }

    pub fn origin(self) -> (Block, [i32; 3]) {
        (
            Block(self.min.map(|n| n.div_euclid(SCALE) as i64)),
            self.min.map(|n| n.rem_euclid(SCALE) as i32),
        )
    }

    pub fn intersects(self, other: Self) -> bool {
        (0..3).all(|i| self.min[i] < other.max[i] && other.min[i] < self.max[i])
    }

    fn range(self) -> Result<([i64; 3], [i64; 3]), Error> {
        let mut start = [0; 3];
        let mut end = [0; 3];
        let mut volume = 1;
        for i in 0..3 {
            let lo = self.min[i].div_euclid(SCALE);
            let hi = (self.max[i] - 1).div_euclid(SCALE);
            start[i] = lo.try_into().map_err(|_| Error::InvalidBox)?;
            end[i] = hi.try_into().map_err(|_| Error::InvalidBox)?;
            volume *= hi - lo + 1;
            if volume > MAX_CELLS {
                return Err(Error::TooLarge);
            }
        }
        Ok((start, end))
    }

    fn visit(self, mut f: impl FnMut(Block) -> Result<(), Error>) -> Result<(), Error> {
        let ([x0, y0, z0], [x1, y1, z1]) = self.range()?;
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    f(Block([x, y, z]))?;
                }
            }
        }
        Ok(())
    }
}

pub struct Space<'a> {
    pub world: &'a World,
    pub shapes: &'a Shapes,
}

impl Space<'_> {
    fn obstacles(&self, b: Block, mut visit: impl FnMut(Block, Aabb)) -> Result<(), WorldError> {
        let get = |b| self.world.get(b).ok().flatten();
        if let Some(v) = self.world.get(b)? {
            for a in self.shapes.resolve(b, v, true, get).bounds(b) {
                visit(b, a)
            }
        }
        if let Some(y) = b.0[1].checked_sub(1) {
            let below = Block([b.0[0], y, b.0[2]]);
            if let Some(v) = get(below)
                && matches!(
                    self.shapes.shape(v),
                    Shape::Fence | Shape::Wall | Shape::Gate(_)
                )
            {
                for a in self.shapes.resolve(below, v, true, get).bounds(below) {
                    visit(below, a)
                }
            }
        }
        Ok(())
    }
    /// Fail the entire query if any covered cell is unavailable.
    pub fn overlaps(&self, area: Aabb) -> Result<Vec<Block>, Error> {
        let mut hits = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        area.visit(|b| {
            self.obstacles(b, |pos, a| {
                if area.intersects(a) && seen.insert(pos) {
                    hits.push(pos)
                }
            })
            .map_err(Error::World)?;
            Ok(())
        })?;
        Ok(hits)
    }
}

mod motion;
pub use motion::Motion;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub block: Block,
    /// Outward face. A ray starting inside the shape has no entry face.
    pub normal: [i64; 3],
    pub distance: f64,
}

impl Space<'_> {
    /// First occupied shape, inclusive reach in blocks. Never see through unknown terrain.
    pub fn raycast(
        &self,
        camera: crate::Camera,
        direction: [f64; 3],
        reach: f64,
    ) -> Result<Option<Hit>, Error> {
        self.raycast_including(camera, direction, reach, None)
    }

    /// Include an otherwise non-targetable full cell without changing the collision palette.
    pub fn raycast_including(
        &self,
        camera: crate::Camera,
        direction: [f64; 3],
        reach: f64,
        include: Option<RuntimeId>,
    ) -> Result<Option<Hit>, Error> {
        self.raycast_matching(camera, direction, reach, |id| Some(id) == include)
    }

    /// Item use can target several non-solid media without changing movement or digging.
    pub fn raycast_matching(
        &self,
        camera: crate::Camera,
        direction: [f64; 3],
        reach: f64,
        include: impl Fn(RuntimeId) -> bool,
    ) -> Result<Option<Hit>, Error> {
        if reach > 4096.0 {
            return Err(Error::TooLarge);
        }
        camera.trace(direction, reach, |b| {
            self.world
                .get(b)
                .map(|cell| {
                    cell.map_or(Shape::Empty, |v| match self.shapes.visual(v) {
                        _ if include(v.id) => Shape::Full,
                        s @ (Shape::Full | Shape::Empty) => s,
                        _ => Shape::Boxes(
                            self.shapes
                                .resolve(b, v, false, |at| self.world.get(at).ok().flatten()),
                        ),
                    })
                })
                .map_err(Error::World)
        })
    }
}

mod interaction;
pub use interaction::{Action, Actor, Rejection};

impl Aabb {
    pub fn size(self) -> [i32; 3] {
        std::array::from_fn(|i| (self.max[i] - self.min[i]) as i32)
    }
}

impl Aabb {
    pub(crate) fn chunks(self) -> impl Iterator<Item = crate::world::ChunkPos> {
        use crate::world::ChunkPos;
        let (min, max) = self.range().expect("validated box");
        let ChunkPos(x0, z0) = Block(min).into();
        let ChunkPos(x1, z1) = Block(max).into();
        (x0..=x1).flat_map(move |x| (z0..=z1).map(move |z| ChunkPos(x, z)))
    }
}
