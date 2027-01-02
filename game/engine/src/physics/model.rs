//! Local units are sixteenths of a cell. Keep neighbourhood-dependent geometry
//! out of the palette and save format.
use super::*;
pub type Part = [u8; 6];
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct Parts {
    data: [Part; 9],
    len: u8,
}
impl Parts {
    pub fn checked(parts: &[Part]) -> Option<Self> {
        if !(1..=9).contains(&parts.len()) {
            return None;
        }
        let mut out = Self::default();
        for &p in parts {
            if (0..3).any(|i| p[i] >= p[i + 3] || p[i + 3] > 16) {
                return None;
            }
            out.push(p);
        }
        Some(out)
    }
    pub fn boxes(&self) -> &[Part] {
        &self.data[..self.len as usize]
    }
    fn push(&mut self, p: Part) {
        self.data[self.len as usize] = p;
        self.len += 1;
    }
    pub fn rotated(mut self, turns: u8) -> Self {
        for p in &mut self.data[..self.len as usize] {
            *p = rotate(*p, turns);
        }
        self
    }
    pub fn bounds(&self, b: Block) -> impl Iterator<Item = Aabb> + '_ {
        self.boxes().iter().filter_map(move |p| {
            Aabb::new(
                b,
                std::array::from_fn(|i| i32::from(p[i]) * (UNIT / 16)),
                std::array::from_fn(|i| i32::from(p[i + 3] - p[i]) * (UNIT / 16)),
            )
            .ok()
        })
    }
}
fn rotate(mut p: Part, turns: u8) -> Part {
    for _ in 0..turns % 4 {
        let [x, y, z, r, t, s] = p;
        p = [16 - s, y, x, 16 - z, t, r];
    }
    p
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Shape {
    Empty,
    Full,
    LowerSlab,
    UpperSlab,
    Stairs(u8, bool),
    Fence,
    Wall,
    Pane,
    Gate(u8),
    OpenGate(u8),
    Cross,
    Boxes(Parts),
}
pub const SIDES: [[i64; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
impl Shape {
    pub fn parts(self, near: impl Fn(u8) -> Shape, solid: bool) -> Parts {
        use Shape::*;
        let mut out = Parts::default();
        match self {
            Empty => (),
            Full => out.push([0, 0, 0, 16, 16, 16]),
            LowerSlab => out.push([0, 0, 0, 16, 8, 16]),
            UpperSlab => out.push([0, 8, 0, 16, 16, 16]),
            Boxes(parts) => return parts,
            Cross => out.push([2, 0, 2, 14, 14, 14]),
            Stairs(d, top) => {
                let d = d % 4;
                let y = if top { 0 } else { 8 };
                out.push([0, 8 - y, 0, 16, 16 - y, 16]);
                let turn = |side: u8, outer: bool| {
                    if let Stairs(f, h) = near(side)
                        && h == top
                        && f % 2 != d % 2
                        && near(if outer { (f % 4 + 2) % 4 } else { f % 4 }) != self
                    {
                        return Some((f % 4 + 4 - d) % 4 == 1);
                    }
                    None
                };
                let mut step = |x, z, r, s| out.push(rotate([x, y, z, r, y + 8, s], d));
                if let Some(right) = turn(d, true) {
                    let x = if right { 8 } else { 0 };
                    step(x, 0, x + 8, 8);
                } else {
                    step(0, 0, 16, 8);
                    if let Some(right) = turn((d + 2) % 4, false) {
                        let x = if right { 8 } else { 0 };
                        step(x, 8, x + 8, 16);
                    }
                }
            }
            Gate(d) | OpenGate(d) => {
                let d = d % 4;
                let open = matches!(self, OpenGate(_));
                if solid {
                    if !open {
                        out.push(rotate([0, 0, 6, 16, 24, 10], d));
                    }
                    return out;
                }
                let lowered = [(d + 1) % 4, (d + 3) % 4]
                    .into_iter()
                    .any(|side| near(side) == Wall);
                let mut add = |mut part: Part| {
                    if lowered {
                        part[1] -= 3;
                        part[4] -= 3;
                    }
                    out.push(rotate(part, d));
                };
                for x in [0, 14] {
                    add([x, 5, 7, x + 2, 16, 9]);
                    if open {
                        add([x, 6, 1, x + 2, 9, 7]);
                        add([x, 12, 1, x + 2, 15, 7]);
                        add([x, 9, 1, x + 2, 12, 3]);
                    }
                }
                if !open {
                    add([2, 6, 7, 14, 9, 9]);
                    add([2, 12, 7, 14, 15, 9]);
                    add([6, 9, 7, 10, 12, 9]);
                }
            }
            Fence | Wall | Pane => {
                let h = if solid && self != Pane { 24 } else { 16 };
                let l = match self {
                    Fence => 6,
                    Wall => 4,
                    _ => 7,
                };
                let links = [0, 1, 2, 3].map(|d| match near(d) {
                    Full => true,
                    Stairs(f, _) => self == Fence && f == (d + 2) % 4,
                    Gate(f) | OpenGate(f) => self != Pane && f % 2 != d % 2,
                    other => other == self,
                });
                let straight = self == Wall
                    && matches!(
                        links,
                        [true, false, true, false] | [false, true, false, true]
                    );
                if straight {
                    out.push(rotate(
                        [5, 0, 0, 11, if solid { 24 } else { 14 }, 16],
                        links[1] as u8,
                    ));
                    return out;
                }
                out.push([l, 0, l, 16 - l, h, 16 - l]);
                for d in 0..4 {
                    if !links[d as usize] {
                        continue;
                    }
                    let mut arm = |p| out.push(rotate(p, d));
                    match self {
                        Fence if !solid => {
                            arm([7, 6, 0, 9, 9, l]);
                            arm([7, 12, 0, 9, 15, l]);
                        }
                        Wall => arm([5, 0, 0, 11, if solid { 24 } else { 14 }, l]),
                        _ => arm([l, 0, 0, 16 - l, h, l]),
                    }
                }
            }
        }
        out
    }
    pub fn preview(self) -> Parts {
        if self == Self::Fence {
            return Parts::checked(&[
                [1, 0, 6, 5, 16, 10],
                [11, 0, 6, 15, 16, 10],
                [5, 6, 7, 11, 9, 9],
                [5, 12, 7, 11, 15, 9],
            ])
            .unwrap();
        }
        self.parts(|d| if d % 2 == 1 { self } else { Self::Empty }, false)
    }
}
#[derive(Default)]
pub struct Shapes {
    physical: BTreeMap<RuntimeId, Shape>,
    visual: BTreeMap<RuntimeId, Shape>,
    doubles: BTreeMap<RuntimeId, RuntimeId>,
    fence_groups: BTreeMap<RuntimeId, crate::registry::StableId>,
    no_fence_support: std::collections::BTreeSet<RuntimeId>,
}
impl Shapes {
    pub fn bind(&mut self, id: RuntimeId, shape: Shape) {
        self.bind_model(id, shape, shape);
    }
    pub fn bind_model(&mut self, id: RuntimeId, physical: Shape, visual: Shape) {
        self.physical.insert(id, physical);
        self.visual.insert(id, visual);
    }
    pub fn bind_fence_group(&mut self, id: RuntimeId, group: crate::registry::StableId) {
        self.fence_groups.insert(id, group);
    }
    pub fn exclude_fence_support(&mut self, id: RuntimeId) {
        self.no_fence_support.insert(id);
    }
    pub fn bind_double(&mut self, id: RuntimeId, double: RuntimeId) {
        self.doubles.insert(id, double);
    }
    pub fn shape(&self, v: Voxel) -> Shape {
        self.physical.get(&v.id).copied().unwrap_or(Shape::Full)
    }
    pub fn visual(&self, v: Voxel) -> Shape {
        self.visual.get(&v.id).copied().unwrap_or(Shape::Full)
    }
    pub fn resolve(
        &self,
        b: Block,
        v: Voxel,
        solid: bool,
        get: impl Fn(Block) -> Option<Voxel>,
    ) -> Parts {
        let shape = if solid { self.shape(v) } else { self.visual(v) };
        shape.parts(
            |d| {
                let [x, y, z] = b.0;
                let [dx, _, dz] = SIDES[d as usize];
                let Some(n) = x
                    .checked_add(dx)
                    .zip(z.checked_add(dz))
                    .and_then(|(x, z)| get(Block([x, y, z])))
                else {
                    return Shape::Empty;
                };
                let other = self.shape(n);
                if shape == Shape::Fence {
                    match other {
                        Shape::Fence
                            if self.fence_groups.get(&v.id) != self.fence_groups.get(&n.id) =>
                        {
                            return Shape::Empty;
                        }
                        Shape::Full if self.no_fence_support.contains(&n.id) => {
                            return Shape::Empty;
                        }
                        _ => {}
                    }
                }
                other
            },
            solid,
        )
    }
    pub fn completes_half(&self, current: Voxel, next: Voxel) -> bool {
        self.doubles.get(&current.id) == Some(&next.id)
    }
    pub fn merges(&self, current: Voxel, next: Voxel, normal: i64) -> bool {
        self.completes_half(current, next)
            && matches!(
                (self.visual(current), normal),
                (Shape::LowerSlab | Shape::Boxes(_), 1) | (Shape::UpperSlab, -1)
            )
    }
}
