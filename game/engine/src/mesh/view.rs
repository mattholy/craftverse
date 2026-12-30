//! Camera frustum culling and bounded GPU uploads. CPU-only planning.

use super::MeshCache;
use crate::coords::Section;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

/// Perspective camera pose in block units. Yaw 0 looks +X, +yaw turns toward +Z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub origin: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

impl Pose {
    pub fn forward(&self) -> [f32; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [cp * cy, sp, cp * sy]
    }

    fn basis(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let f = self.forward();
        let r = normalize([-f[2], 0.0, f[0]]);
        let u = normalize(cross(r, f));
        (f, r, u)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = dot(v, v).sqrt();
    if len == 0.0 {
        return [0.0; 3];
    }
    [v[0] / len, v[1] / len, v[2] / len]
}

/// Six half-spaces with `n·p + d >= 0` inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum {
    planes: [[f32; 4]; 6],
}

impl Frustum {
    pub fn from_pose(pose: Pose) -> Self {
        let (f, r, u) = pose.basis();
        let tan_y = (pose.fov_y * 0.5).tan();
        let tan_x = tan_y * pose.aspect;
        let o = pose.origin;
        let fo = dot(f, o);
        let ro = dot(r, o);
        let uo = dot(u, o);
        let side = |n: [f32; 3], d: f32| [n[0], n[1], n[2], d];
        let planes = [
            side(f, -fo - pose.near),
            side(scale(f, -1.0), fo + pose.far),
            side(sub(scale(f, tan_x), r), ro - fo * tan_x),
            side(add(scale(f, tan_x), r), -ro - fo * tan_x),
            side(sub(scale(f, tan_y), u), uo - fo * tan_y),
            side(add(scale(f, tan_y), u), -uo - fo * tan_y),
        ];
        Self { planes }
    }

    pub fn contains_point(&self, p: [f32; 3]) -> bool {
        self.planes
            .iter()
            .all(|pl| pl[0] * p[0] + pl[1] * p[1] + pl[2] * p[2] + pl[3] >= 0.0)
    }

    /// Conservative p-vertex test against every plane.
    pub fn intersects_aabb(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        self.planes.iter().all(|pl| {
            let px = if pl[0] >= 0.0 { max[0] } else { min[0] };
            let py = if pl[1] >= 0.0 { max[1] } else { min[1] };
            let pz = if pl[2] >= 0.0 { max[2] } else { min[2] };
            pl[0] * px + pl[1] * py + pl[2] * pz + pl[3] >= 0.0
        })
    }
}

fn scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// World AABB of a 16³ section in block units.
pub fn section_aabb(section: Section) -> ([f32; 3], [f32; 3]) {
    let min = [
        (section.0[0] * 16) as f32,
        (section.0[1] * 16) as f32,
        (section.0[2] * 16) as f32,
    ];
    let max = [min[0] + 16.0, min[1] + 16.0, min[2] + 16.0];
    (min, max)
}

/// One frame of draw/upload decisions.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FramePlan {
    pub draw: Vec<Section>,
    pub upload: Vec<Section>,
    pub upload_bytes: usize,
    pub visible: usize,
    pub missing: usize,
}

#[derive(Debug)]
struct Resident {
    bytes: usize,
    mesh: Option<Weak<()>>,
}

impl Resident {
    fn live(&self) -> bool {
        self.mesh
            .as_ref()
            .is_none_or(|mesh| mesh.strong_count() > 0)
    }
}

/// Holds resident meshes and admits uploads under a byte budget per frame.
#[derive(Debug)]
pub struct ViewPlanner {
    resident: BTreeMap<Section, Resident>,
    budget: usize,
}

impl ViewPlanner {
    pub fn new(budget: usize) -> Self {
        Self {
            resident: BTreeMap::new(),
            budget,
        }
    }

    pub fn resident_bytes(&self) -> usize {
        self.resident
            .values()
            .filter(|r| r.live())
            .map(|r| r.bytes)
            .sum()
    }

    pub fn is_resident(&self, section: Section) -> bool {
        self.resident.get(&section).is_some_and(Resident::live)
    }

    /// `visible` is the frustum-culled candidate list in stable order with payload sizes.
    /// For immutable payloads only. Use frame_cached for editable terrain.
    pub fn frame(&mut self, visible: &[(Section, usize)]) -> FramePlan {
        self.plan(visible, None)
    }

    /// Match CPU mesh identity as well as byte size. A missing mesh cannot
    /// enter the draw list, even if a previous build still fit the budget.
    pub fn frame_cached(&mut self, visible: &[(Section, usize)], cache: &MeshCache) -> FramePlan {
        self.resident.retain(|_, r| r.live());
        self.plan(visible, Some(cache))
    }

    fn plan(&mut self, visible: &[(Section, usize)], cache: Option<&MeshCache>) -> FramePlan {
        let mut plan = FramePlan {
            visible: visible.len(),
            ..FramePlan::default()
        };
        let mut budget = self.budget;
        for &(section, bytes) in visible {
            let mesh = if let Some(cache) = cache {
                let Some(mesh) = cache.get(section) else {
                    self.resident.remove(&section);
                    plan.missing += 1;
                    continue;
                };
                Some(Arc::downgrade(&mesh.identity))
            } else {
                None
            };
            if self.resident.get(&section).is_some_and(|r| {
                r.bytes == bytes
                    && match (&r.mesh, &mesh) {
                        (Some(old), Some(new)) => Weak::ptr_eq(old, new),
                        (None, None) => true,
                        _ => false,
                    }
            }) {
                plan.draw.push(section);
                continue;
            }
            self.resident.remove(&section);
            if bytes <= budget {
                budget -= bytes;
                self.resident.insert(section, Resident { bytes, mesh });
                plan.upload.push(section);
                plan.upload_bytes += bytes;
                plan.draw.push(section);
            } else {
                plan.missing += 1;
            }
        }
        plan
    }

    /// Visible sections that are not resident, in the same order as `visible`.
    pub fn missing(&self, visible: &[(Section, usize)]) -> Vec<Section> {
        visible
            .iter()
            .filter(|(s, bytes)| {
                !self
                    .resident
                    .get(s)
                    .is_some_and(|r| r.live() && r.bytes == *bytes)
            })
            .map(|(s, _)| *s)
            .collect()
    }

    /// Drop resident meshes outside `keep`.
    pub fn retain(&mut self, keep: impl Fn(Section) -> bool) {
        self.resident.retain(|section, _| keep(*section));
    }
}

/// Collect visible section payloads for a pose, sorted by section key.
pub fn cull(
    pose: Pose,
    sections: impl IntoIterator<Item = (Section, usize)>,
) -> Vec<(Section, usize)> {
    let frustum = Frustum::from_pose(pose);
    let mut out: Vec<(Section, usize)> = sections
        .into_iter()
        .filter(|(s, _)| {
            let (min, max) = section_aabb(*s);
            frustum.intersects_aabb(min, max)
        })
        .collect();
    out.sort();
    out
}

/// Deterministic visibility set used by fixed-path budget tests.
pub fn visible_set(pose: Pose, sections: &[(Section, usize)]) -> BTreeSet<Section> {
    cull(pose, sections.iter().copied())
        .into_iter()
        .map(|(s, _)| s)
        .collect()
}
