mod camera;
pub use camera::Avatar;
mod horizon;
mod occlusion;
use super::*;
use craftverse_engine::mesh::{
    Face, FramePlan, Frustum, MeshCache, Pose, ViewPlanner, cull, screen_px,
};
use craftverse_engine::physics::Shape;
use craftverse_engine::{
    lighting::Light,
    mesh::{Quad, section_mesh},
    world::Commit,
};

pub type Patch = [f32; 9];
const UPLOAD: usize = 1024 * 1024;
const RANGE: i64 = 10;

// Only presentation may consult a wall clock. Keep physics, edits, random
// streams and collision-window admission independent of the rendering budget.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=performance,js_name=now)]
    fn performance_now() -> f64;
}
struct MeshSlice {
    #[cfg(target_arch = "wasm32")]
    start: f64,
    #[cfg(not(target_arch = "wasm32"))]
    start: std::time::Instant,
}
impl MeshSlice {
    fn begin() -> Self {
        Self {
            #[cfg(target_arch = "wasm32")]
            start: performance_now(),
            #[cfg(not(target_arch = "wasm32"))]
            start: std::time::Instant::now(),
        }
    }
    fn expired(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        let ms = performance_now() - self.start;
        #[cfg(not(target_arch = "wasm32"))]
        let ms = self.start.elapsed().as_secs_f64() * 1000.;
        ms >= 14.
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Dynamic,
    Horizon(usize),
    Near(Section),
    Far(ChunkPos),
}
#[derive(Default)]
pub struct Frame {
    pub horizon_m: f32,
    pub mask_chunks: f32,
    pub draw: Vec<Key>,
    pub upload: Vec<(Key, Vec<Patch>)>,
    pub missing: usize,
    pub levels: [usize; 3],
}

struct Tile {
    step: i64,
    min: f32,
    max: f32,
}
pub(super) struct Landscape {
    lighting: BTreeMap<Section, Vec<Light>>,
    cache: MeshCache,
    models: BTreeMap<Section, Vec<Patch>>,
    sizes: BTreeMap<Section, usize>,
    planner: ViewPlanner,
    dirty: BTreeSet<ChunkPos>,
    far: BTreeMap<ChunkPos, Tile>,
    horizon: horizon::Horizon,
    fixed: bool,
    occlusion: Option<occlusion::Depth>,
}

impl Default for Landscape {
    fn default() -> Self {
        Self {
            lighting: Default::default(),
            cache: MeshCache::new(),
            models: Default::default(),
            sizes: Default::default(),
            planner: ViewPlanner::new(UPLOAD),
            dirty: Default::default(),
            far: Default::default(),
            horizon: Default::default(),
            fixed: false,
            occlusion: None,
        }
    }
}

impl Landscape {
    pub(super) fn edited(&mut self, edit: &Commit) {
        self.cache.edited(edit);
        for &pos in edit.revisions.keys() {
            self.changed(pos);
            for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let neighbor = ChunkPos(pos.0 + dx, pos.1 + dz);
                self.far.remove(&neighbor);
                self.horizon.edited(neighbor);
            }
        }
    }
    pub(super) fn changed(&mut self, p: ChunkPos) {
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            self.dirty.insert(ChunkPos(p.0 + dx, p.1 + dz));
        }
    }
    pub fn retained(&self, k: Key) -> bool {
        match k {
            Key::Dynamic => false,
            Key::Horizon(page) => self.horizon.keep(page),
            Key::Near(s) => self.planner.is_resident(s),
            Key::Far(p) => self.far.contains_key(&p),
        }
    }
}

fn patch(min: [i64; 3], face: Face, span: [u32; 2], material: u64) -> Patch {
    // Low three bits are the face, the remaining bits select a tile set.
    let tile = material >> 24;
    let [_, r, g, b] = (material as u32)
        .to_be_bytes()
        .map(|n| if tile > 0 { 1. } else { n as f32 / 255. });
    let [x, y, z] = min.map(|a| a as f32);
    [
        x,
        y,
        z,
        (tile * 8 + face as u64) as f32,
        r,
        g,
        b,
        span[0] as f32,
        span[1] as f32,
    ]
}
fn shaded(q: &Quad, light: Light, rgb: u64) -> Patch {
    let mut p = patch(q.block.0, q.face, q.span, rgb);
    illuminate(&mut p, light);
    p
}
fn illuminate(p: &mut Patch, light: Light) {
    let sky = 0.46 + 0.54 * f32::from(light.sky) / 15.;
    let local = f32::from(light.local) / 15.;
    for (v, warm) in p[4..7].iter_mut().zip([0.68, 0.43, 0.22]) {
        *v = *v * sky + warm * local;
    }
}
// Positive codes above the 11-bit tile range store the depth in sixteenths.
// Each element costs one instance. Code 17 is a pair of crossed cutout planes.
fn model_patches(
    out: &mut Vec<Patch>,
    b: Block,
    entry: &materials::Entry,
    parts: craftverse_engine::physics::Parts,
    light: Light,
) {
    let mut base = patch(b.0, Face::PosX, [1, 1], entry.render());
    illuminate(&mut base, light);
    if entry.geometry == Shape::Cross {
        base[3] += 17. * 16384.;
        out.push(base);
        return;
    }
    for &[x, y, z, r, t, s] in parts.boxes() {
        let mut p = base;
        for (i, n) in [x, y, z].into_iter().enumerate() {
            p[i] += f32::from(n) / 16.
        }
        p[3] += f32::from(s - z) * 16384.;
        p[7] = f32::from(r - x) / 16.;
        p[8] = f32::from(t - y) / 16.;
        out.push(p);
    }
}
// A sampled plant keeps its actual material and one-block footprint.
fn ground_cover(out: &mut Vec<Patch>, at: [i64; 3], entry: &materials::Entry) {
    if entry.geometry == Shape::Cross {
        let mut q = patch(at, Face::PosX, [1; 2], entry.render());
        q[3] += 17. * 16384.;
        out.push(q);
    } else {
        cuboid(out, at, [1; 3], entry.render());
    }
}

// A distant box occupies one instance, including its hidden faces. Negative
// codes distinguish boxes from exact quads. The shader expands only the three
// camera-facing sides. Store the top block Y for height and silhouette checks.
fn cuboid(out: &mut Vec<Patch>, [x, y, z]: [i64; 3], [w, h, d]: [i64; 3], material: u64) {
    // Eleven bits for the texture ID and thirteen for depth fit exactly in f32.
    // Only chunk-aligned merged runs can exceed 4096 voxels.
    debug_assert!((1..=65536).contains(&d) && (d <= 4096 || d % 16 == 0) && material >> 24 <= 1365);
    let depth = if d <= 4096 { d - 1 } else { 4095 + d / 16 };
    let mut q = patch(
        [x, y + h - 1, z],
        Face::PosY,
        [w as u32, h as u32],
        material,
    );
    q[3] = -1. - (depth * 2048 + (material >> 24) as i64) as f32;
    out.push(q)
}

// Bound the projected width of each sample, with an overlap at each switch.
fn stride(px: f32, last: Option<i64>) -> i64 {
    match last {
        Some(2) if px >= 48. => 2,
        Some(4) if (22. ..65.).contains(&px) => 4,
        Some(8) if px <= 28. => 8,
        _ if px >= 54. => 2,
        _ if px >= 25. => 4,
        _ => 8,
    }
}

impl Play {
    pub fn probe(&mut self, path: u32) {
        self.landscape.fixed = path == 3;
        if path == 4 && self.landscape.occlusion.is_none() {
            self.landscape.occlusion = Some(Default::default())
        }
    }
    fn refresh(&mut self) {
        let l = &mut self.landscape;
        if l.dirty.is_empty() {
            return;
        }
        let dirty = std::mem::take(&mut l.dirty);
        l.sizes
            .retain(|s, _| !dirty.contains(&ChunkPos(s.0[0], s.0[2])));
        for p in dirty {
            let Ok(chunk) = self.world.chunk(p) else {
                continue;
            };
            for (y, data) in chunk.sections() {
                let s = Section([p.0, y, p.1]);
                let neighbors = Face::ALL.map(|f| {
                    let [dx, _, dz] = f.normal();
                    self.loaded.contains(&ChunkPos(p.0 + dx, p.1 + dz))
                });
                l.cache.ensure_world_filtered(
                    s,
                    chunk.revision(),
                    data,
                    neighbors,
                    &self.world,
                    |source, at, other| {
                        source.id.index() as usize == self.materials.liquid
                            && self.algorithm == Algorithm::Terrain
                            && self.materials.waterlogged(&self.generator, at, other)
                    },
                );
                let mut models = Vec::new();
                if !data.uniform().is_some_and(|v| {
                    self.materials.entries[v.id.index() as usize].geometry == Shape::Full
                }) {
                    for (local, v) in data.cells() {
                        let entry = &self.materials.entries[v.id.index() as usize];
                        if entry.geometry == Shape::Full
                            || self
                                .game
                                .circuit
                                .as_ref()
                                .is_some_and(|c| c.thin(&entry.state.id))
                        {
                            continue;
                        }
                        let b = s.block(local).unwrap();
                        let parts = self
                            .shapes
                            .resolve(b, v, false, |at| self.world.get(at).ok().flatten());
                        let light = self.light.get(b).unwrap_or(Light { sky: 15, local: 0 });
                        model_patches(&mut models, b, entry, parts, light);
                    }
                }
                let bytes = (l.cache.quads(s).unwrap().len() + models.len()) * size_of::<Patch>();
                if models.is_empty() {
                    l.models.remove(&s);
                } else {
                    l.models.insert(s, models);
                }
                if bytes > 0 {
                    l.sizes.insert(s, bytes);
                }
            }
        }
        l.models.retain(|s, _| l.sizes.contains_key(s));
        l.cache.retain(|s| l.sizes.contains_key(&s));
        // Lighting can cross a section even when its geometry hasn't changed.
        l.lighting.retain(|s, _| l.sizes.contains_key(s));
        let mut relit = BTreeSet::new();
        for &s in l.sizes.keys() {
            let samples: Vec<_> = l
                .cache
                .quads(s)
                .unwrap()
                .iter()
                .map(|q| {
                    let mut sample = q
                        .face
                        .neighbor(q.block)
                        .and_then(|b| self.light.get(b))
                        .unwrap_or(Light { sky: 15, local: 0 });
                    if let Some(state) = q.surface.state {
                        sample.local = sample.local.max(state.brightness.level());
                    }
                    sample
                })
                .collect();
            if l.lighting.get(&s) != Some(&samples) {
                l.lighting.insert(s, samples);
                relit.insert(s);
            }
        }
        l.planner
            .retain(|s| l.sizes.contains_key(&s) && !relit.contains(&s));
    }

    fn distant(&self, pos: ChunkPos, step: i64) -> (Tile, Vec<Patch>) {
        let mut out = Vec::new();
        let mut low = i64::MAX;
        let mut high = i64::MIN;
        if step == 1 || !self.fragments(pos).is_empty() {
            // Rebuild edited footprints from the same recipe and journal, including
            // removed cells and unsupported spans that a height field would fill.
            let sections = self.sections(pos, &self.columns(pos));
            let mut layers = sections.iter().peekable();
            while let Some((&y, section)) = layers.next() {
                // Keep a solid stack compressed. A hole, an edit or a change of
                // material ends the run and retains the exact boundary below.
                if let Some(v) = section.uniform()
                    && self.materials.entries[v.id.index() as usize].geometry == Shape::Full
                {
                    let mut end = y + 1;
                    while layers
                        .next_if(|&(sy, row)| *sy == end && row.uniform() == Some(v))
                        .is_some()
                    {
                        end += 1;
                    }
                    low = low.min(y * SIDE);
                    high = high.max(end * SIDE);
                    cuboid(
                        &mut out,
                        [pos.0 * SIDE, y * SIDE, pos.1 * SIDE],
                        [SIDE, (end - y) * SIDE, SIDE],
                        self.materials.entries[v.id.index() as usize].render(),
                    );
                    continue;
                }
                let s = Section([pos.0, y, pos.1]);
                let quads = section_mesh(s, section, |b| {
                    let (other, local) = b.split();
                    if ChunkPos::from(b) != pos {
                        return None;
                    }
                    sections.get(&other.0[1])?.get(local)
                });
                for (local, v) in section.cells() {
                    let entry = &self.materials.entries[v.id.index() as usize];
                    if entry.geometry == Shape::Full {
                        continue;
                    }
                    let b = s.block(local).unwrap();
                    let parts = self.shapes.resolve(b, v, false, |at| {
                        if ChunkPos::from(at) != pos {
                            return self
                                .window
                                .journal
                                .get(&at.into())
                                .and_then(|m| m.get(&at))
                                .copied()
                                .flatten();
                        }
                        let (other, local) = at.split();
                        sections.get(&other.0[1])?.get(local)
                    });
                    low = low.min(b.0[1]);
                    high = high.max(b.0[1] + 1);
                    model_patches(&mut out, b, entry, parts, Light { sky: 15, local: 0 });
                }
                for q in quads {
                    if self.materials.entries[q.surface.material.index() as usize].geometry
                        != Shape::Full
                    {
                        continue;
                    }
                    low = low.min(q.block.0[1]);
                    high = high.max((y + 1) * SIDE);
                    out.push(patch(
                        q.block.0,
                        q.face,
                        q.span,
                        self.materials.entries[q.surface.material.index() as usize].render(),
                    ));
                }
            }
            return (
                Tile {
                    step,
                    min: low as f32,
                    max: high as f32,
                },
                out,
            );
        }
        let sampler = self.sampler();
        // A zero stride requests one surface sample per block, without
        // rebuilding unedited underground meshes beyond the simulation ring.
        let sample = step.max(1);
        if self.algorithm == Algorithm::Cavern {
            let d = sampler.as_ref().expect("playable cavern");
            let [min, end] = d.definition().bounds;
            return (
                Tile {
                    step,
                    min: min as f32,
                    max: end as f32,
                },
                self.cavern_mesh(d, [pos.0 * SIDE, pos.1 * SIDE], SIDE, sample),
            );
        }
        for dx in (0..SIDE).step_by(sample as usize) {
            for dz in (0..SIDE).step_by(sample as usize) {
                let (x, z) = (pos.0 * SIDE + dx, pos.1 * SIDE + dz);
                let (col, bottom) =
                    self.column_profile(sampler.as_ref(), x + sample / 2, z + sample / 2);
                if col[0] == i32::MIN {
                    continue;
                }
                let top = i64::from(col[1]);
                let depth = if let Some(base) = bottom {
                    top - base + 1
                } else if self.is_terrain() {
                    65.max(top + 1)
                } else {
                    65
                };
                low = low.min(top - depth + 1);
                high = high.max(top + 1);
                let m = if col[1] > col[0] { col[6] } else { col[2] };
                cuboid(
                    &mut out,
                    [x, top - depth + 1, z],
                    [sample, depth, sample],
                    self.materials.entries[m as usize].render(),
                );
                // A sampled plant is one voxel, never an entire terrain footprint.
                if col[3] >= 0 {
                    high = high.max(top + 2);
                    let at = Block([x + sample / 2, top + 1, z + sample / 2]);
                    let entry = &self.materials.entries[col[3] as usize];
                    ground_cover(&mut out, at.0, entry);
                }
            }
        }
        if out.is_empty() {
            low = 0;
            high = 0;
        }
        let parts = self.sample_landmarks(sampler.as_ref(), pos, false, sample);
        // Coarse ambient occlusion for ground samples under an overhang.
        // Use only the local silhouette; exact meshes use propagated light.
        if !parts.is_empty() {
            for q in &mut out {
                let x = q[0] + q[7] * 0.5;
                let z = q[2] + q[7] * 0.5;
                let mut occlusion = 0.0_f32;
                for part in &parts {
                    let [u, h, v] = part.min.map(|n| n as f32);
                    let [w, dy, d] = part.size.map(|n| n as f32);
                    if h + dy <= q[1] + 1. {
                        continue;
                    }
                    let dx = (x - (u + w * 0.5)).abs() / (w * 0.5 + q[7] * 0.5);
                    let dz = (z - (v + d * 0.5)).abs() / (d * 0.5 + q[7] * 0.5);
                    occlusion = occlusion.max((1. - dx.max(dz)) * 0.46);
                }
                for v in &mut q[4..7] {
                    *v *= 1. - occlusion;
                }
            }
        }
        for part in parts {
            high = high.max(part.min[1] + part.size[1]);
            cuboid(
                &mut out,
                part.min,
                part.size,
                self.materials.entries[part.material].render(),
            );
        }
        (
            Tile {
                step,
                min: low as f32,
                max: high as f32,
            },
            out,
        )
    }

    pub fn keep(&self, key: Key) -> bool {
        self.landscape.retained(key)
    }

    pub fn frame(&mut self, pose: Pose, height: u32) -> Frame {
        let slice = MeshSlice::begin();
        self.refresh();
        let mut output = Frame::default();
        let l = &mut self.landscape;
        let visible = cull(pose, l.sizes.iter().map(|(&s, &size)| (s, size)));
        let FramePlan {
            draw,
            upload,
            missing,
            ..
        } = l.planner.frame_cached(&visible, &l.cache);
        output.missing = missing;
        for s in upload {
            let data = l
                .cache
                .quads(s)
                .unwrap()
                .iter()
                .zip(&l.lighting[&s])
                .filter(|(q, _)| {
                    self.materials.entries[q.surface.material.index() as usize].geometry
                        == Shape::Full
                        && self.game.circuit.as_ref().is_none_or(|c| {
                            !c.thin(
                                &self.materials.entries[q.surface.material.index() as usize]
                                    .state
                                    .id,
                            )
                        })
                })
                .map(|(q, &light)| {
                    shaded(
                        q,
                        light,
                        self.materials.entries[q.surface.material.index() as usize].render(),
                    )
                })
                .chain(l.models.get(&s).into_iter().flatten().copied())
                .collect();
            output.upload.push((Key::Near(s), data));
        }
        let pending: BTreeSet<_> = l
            .planner
            .missing(&visible)
            .into_iter()
            .map(|s| ChunkPos(s.0[0], s.0[2]))
            .collect();
        output.draw.extend(
            draw.into_iter()
                .filter(|s| !pending.contains(&ChunkPos(s.0[0], s.0[2])))
                .map(Key::Near),
        );
        let center = ChunkPos::from(self.actor.body.origin().0);
        let frustum = Frustum::from_pose(pose);
        let mut candidates = vec![];
        // Cover the trailing strip until the replacement horizon is resident.
        // It belonged to the hole in the old bank, so reusing its fine tiles
        // cannot overlap the old distant surface.
        let previous = l.horizon.visible_center();
        l.far.retain(|p, tile| {
            if (p.0 - center.0).abs().max((p.1 - center.1).abs()) <= RANGE {
                return true;
            }
            let keep = previous.is_some_and(|c| (p.0 - c.0).abs().max((p.1 - c.1).abs()) <= RANGE);
            let x = (p.0 * SIDE) as f32;
            let z = (p.1 * SIDE) as f32;
            if keep && frustum.intersects_aabb([x, tile.min, z], [x + 16., tile.max, z + 16.]) {
                output.draw.push(Key::Far(*p));
            }
            keep
        });
        for dx in -RANGE..=RANGE {
            for dz in -RANGE..=RANGE {
                let pos = ChunkPos(center.0 + dx, center.1 + dz);
                if self.loaded.contains(&pos) && !pending.contains(&pos) {
                    continue;
                }
                // Edited tiles replace a full-resolution mesh as it leaves the collision window.
                let priority = if self.window.journal.contains_key(&pos) {
                    -1
                } else {
                    dx * dx + dz * dz
                };
                candidates.push((priority, pos));
            }
        }
        candidates.sort_unstable();
        let cavern = self.algorithm == Algorithm::Cavern;
        let edge_bytes = if cavern { 4 * size_of::<Patch>() } else { 0 };
        // The planner counts quads before model filtering. Use the actual
        // upload size so newly visible columns can use the remaining space.
        let upload_bytes = output
            .upload
            .iter()
            .map(|(_, v)| v.len() * size_of::<Patch>())
            .sum::<usize>();
        let mut bytes = UPLOAD.saturating_sub(upload_bytes + edge_bytes);
        if cavern {
            // A steep turn can consume an entire frame's upload allowance on
            // previously hidden sections. Cache a backup before that happens.
            for &pos in &self.loaded {
                if bytes < 8192 {
                    break;
                }
                if pending.contains(&pos)
                    || self.landscape.far.contains_key(&pos)
                    || self.window.journal.contains_key(&pos)
                {
                    continue;
                }
                let (tile, data) = self.distant(pos, SIDE / 2);
                let size = data.len() * size_of::<Patch>();
                if size > bytes {
                    break;
                }
                bytes -= size;
                output.upload.push((Key::Far(pos), data));
                self.landscape.far.insert(pos, tile);
            }
        }
        let mut work = 0;
        for (_, pos) in candidates {
            let x = (pos.0 * SIDE) as f32;
            let z = (pos.1 * SIDE) as f32;
            let distance = (x + 8. - pose.origin[0]).hypot(z + 8. - pose.origin[2]);
            let old = self.landscape.far.get(&pos).map(|t| t.step);
            let step = if self.window.journal.contains_key(&pos) {
                1
            } else {
                if self.landscape.fixed {
                    4
                } else {
                    let px = screen_px(16., distance, height as f32, pose.fov_y);
                    if distance < if old == Some(0) { 88. } else { 72. } {
                        0
                    } else {
                        stride(px, old).min(if self.horizon_budget >= 8192 * 1024 {
                            2
                        } else {
                            8
                        })
                    }
                }
            };
            if old != Some(step) {
                // A cold cavern can expose several storeys through one missing
                // footprint. Cover new tiles first, including loaded chunks
                // waiting for newly visible sections on a turn. Never cover
                // an edit with sampled terrain.
                let preview = cavern && old.is_none() && step != 1 && bytes >= 2048;
                let refine =
                    !preview && work < 12 && bytes >= 8192 && (work == 0 || !slice.expired());
                if refine || preview {
                    let (tile, data) = self.distant(pos, if refine { step } else { SIDE });
                    let size = data.len() * size_of::<Patch>();
                    work += usize::from(refine);
                    // Leave the previous mesh drawable until its replacement fits.
                    if size <= bytes {
                        bytes -= size;
                        output.upload.push((Key::Far(pos), data));
                        self.landscape.far.insert(pos, tile);
                    }
                }
                if self.landscape.far.get(&pos).is_none_or(|t| t.step != step) {
                    output.missing += 1;
                }
            }
            if let Some(tile) = self.landscape.far.get(&pos) {
                output.levels[match tile.step {
                    0..=2 => 0,
                    4 => 1,
                    _ => 2,
                }] += 1;
                if frustum.intersects_aabb([x, tile.min, z], [x + 16., tile.max, z + 16.]) {
                    output.draw.push(Key::Far(pos));
                }
            }
        }
        let mut parts = Vec::new();
        if let Some(drops) = self.sim.drops.get(&self.instance) {
            for drop in drops {
                if self.loaded.contains(&Block(drop.at).into()) {
                    let (min, material) = drop.visual(self);
                    let mut p = patch([0; 3], Face::PosX, [1; 2], material);
                    p[..3].copy_from_slice(&min);
                    // Model 18 maps a full tile onto a quarter-block pickup.
                    p[3] += 18. * 16384.;
                    p[7..].fill(0.25);
                    parts.push(p);
                }
            }
        }
        for [x, y, z, yaw] in self.visitors() {
            prism(
                &mut parts,
                [x - 0.27, y - 1.55, z - 0.22],
                [0.54, 1., 0.44],
                0x2989bf,
            );
            prism(&mut parts, [x - 0.3, y - 0.55, z - 0.3], [0.6; 3], 0xfbd6aa);
            prism(
                &mut parts,
                [
                    x - 0.08 + 0.28 * yaw.cos(),
                    y - 0.28,
                    z - 0.08 + 0.28 * yaw.sin(),
                ],
                [0.16; 3],
                0x162443,
            );
        }
        if let Some(c) = self.sim.cycles.get(&self.instance) {
            if let Some(net) = &self.game.circuit {
                for p in &c.ports {
                    let Ok(Some(v)) = self.world.get(Block(p.at)) else {
                        continue;
                    };
                    let entry = &self.materials.entries[v.id.index() as usize];
                    if entry.state.id != p.id {
                        continue;
                    }
                    let [x, y, z] = p.at.map(|v| v as f32);
                    if p.id == net.machine
                        || p.id == net.hopper
                        || p.id == net.relay
                        || p.id == net.inverter
                        || p.id == net.lever
                    {
                        let [dx, _, dz] = p.end(false);
                        let sx = (dx - p.at[0]) as f32;
                        let sz = (dz - p.at[2]) as f32;
                        prism(
                            &mut parts,
                            [x + 0.4 + 0.31 * sx, y + 1., z + 0.4 + 0.31 * sz],
                            [0.2, 0.08, 0.2],
                            if p.level > 0 { 0xff5522 } else { 0x66221c },
                        );
                    } else if p.id == net.wire {
                        let tint = if p.level == 0 { entry.rgb } else { 0xff3322 };
                        for (i, a) in flow::around(p.at).iter().enumerate().take(5).skip(1) {
                            if c.ports.iter().any(|v| v.at == *a) {
                                let horizontal = i < 3;
                                let offset = if i == 2 || i == 4 { 0. } else { 0.4 };
                                let (dx, dz, w, d) = if horizontal {
                                    (offset, 0.4, 0.6, 0.2)
                                } else {
                                    (0.4, offset, 0.2, 0.6)
                                };
                                prism(&mut parts, [x + dx, y + 0.008, z + dz], [w, 0.04, d], tint);
                            }
                        }
                        prism(
                            &mut parts,
                            [x + 0.34, y + 0.01, z + 0.34],
                            [0.32, 0.05, 0.32],
                            tint,
                        );
                    } else if p.id == net.button {
                        prism(
                            &mut parts,
                            [x + 0.22, y, z + 0.25],
                            [0.56, if p.level > 0 { 0.08 } else { 0.18 }, 0.5],
                            entry.rgb,
                        );
                    } else if p.id == net.door {
                        let open = entry.state.properties["open"] == "true";
                        let (w, d) = if open { (0.13, 1.) } else { (1., 0.13) };
                        prism(&mut parts, [x, y, z], [w, 1., d], entry.rgb);
                        for j in [0.07, 0.82] {
                            prism(
                                &mut parts,
                                [x - 0.01, y + j, z - 0.01],
                                [w + 0.02, 0.08, d + 0.02],
                                0x744c2a,
                            );
                        }
                        if entry.state.properties["half"] == "lower" {
                            prism(
                                &mut parts,
                                [x + w - 0.17, y + 0.76, z + d - 0.17],
                                [0.22, 0.11, 0.22],
                                0xf3c154,
                            );
                        }
                    }
                }
            }
            if let Some(s) = &c.shot {
                prism(
                    &mut parts,
                    s.pos.map(|v| v as f32 / 1024. - 0.08),
                    [0.16; 3],
                    0xecc683,
                );
            }
            for m in &c.mobs {
                if !self.loaded.contains(&ChunkPos::from(Block(m.at))) {
                    continue;
                }
                let [x, y, z] = m.position().map(|i| i as f32);
                let kind = self.kind(&m.kind);
                let tint = kind.phase(m).map_or(kind.color, |v| v.tint);
                prism(
                    &mut parts,
                    [x + 0.1, y + 0.24, z + 0.14],
                    [0.8, 0.46, 0.67],
                    tint,
                );
                prism(
                    &mut parts,
                    [x + 0.24, y + 0.48, z + 0.52],
                    [0.52, 0.5, 0.46],
                    tint,
                );
                for dx in [0.2, 0.65] {
                    for dz in [0.2, 0.61] {
                        prism(
                            &mut parts,
                            [x + dx, y, z + dz],
                            [0.15, 0.25, 0.15],
                            0x47362b,
                        );
                    }
                    prism(
                        &mut parts,
                        [x + dx, y + 0.88, z + 0.68],
                        [0.15, 0.23, 0.12],
                        tint,
                    );
                    prism(
                        &mut parts,
                        [x + dx * 0.7 + 0.15, y + 0.73, z + 0.97],
                        [0.09, 0.1, 0.03],
                        0x162135,
                    );
                }
            }
            for &at in &c.burning {
                if self.loaded.contains(&Block(at).into()) {
                    let [x, y, z] = at.map(|a| a as f32);
                    let h = 0.5 + 0.12 * ((c.tick % 30) as f32 * 0.21 + x).sin();
                    for i in 0..3 {
                        prism(
                            &mut parts,
                            [x + 0.1 + i as f32 * 0.26, y + 1., z + 0.28],
                            [0.23, h * (1. + (i % 2) as f32 * 0.5), 0.42],
                            0xff6815,
                        );
                    }
                }
            }
        }
        let mut horizon = std::mem::take(&mut self.landscape.horizon);
        horizon.advance_sliced(
            self,
            center,
            bytes.saturating_sub(parts.len() * size_of::<Patch>()),
            &mut output,
            Some((&slice, pose, height)),
        );
        if cavern && horizon.visible_center().is_none() {
            self.close_cavern_edges(center, &mut parts);
        }
        if !parts.is_empty() {
            output.draw.push(Key::Dynamic);
            output.upload.push((Key::Dynamic, parts));
        }
        if output.missing == 0 && horizon.visible_center().is_some_and(|p| p != center) {
            output.mask_chunks = RANGE as f32;
        }
        if previous != horizon.visible_center() {
            // The replacement now covers the old trailing strip.
            output.draw.retain(|key| {
                !matches!(key, Key::Far(p) if
                (p.0 - center.0).abs().max((p.1 - center.1).abs()) > RANGE)
            });
        }
        self.landscape.horizon = horizon;
        if let Some(mut depth) = self.landscape.occlusion.take() {
            depth.filter(self, pose, &mut output);
            self.landscape.occlusion = Some(depth);
        }
        output
    }
}

fn prism(out: &mut Vec<Patch>, min: [f32; 3], size: [f32; 3], color: u32) {
    for f in Face::ALL {
        let mut p = patch([0; 3], f, [1; 2], u64::from(color));
        for i in 0..3 {
            p[i] = min[i] + if f.normal()[i] > 0 { size[i] - 1. } else { 0. }
        }
        let [u, v] = f.plane();
        p[7] = size[u];
        p[8] = size[v];
        out.push(p)
    }
}

#[test]
fn whole_footprints_survive_level_changes_and_settle() {
    let mut play = Play::new(14, true);
    play.actor.body = play.game.actor.body(Block([5487, 2577, -20826])).unwrap();
    while play.stream() {}
    let mut pose = Pose {
        origin: play.eye().try_into().unwrap(),
        yaw: 0.,
        pitch: -0.48,
        fov_y: 70f32.to_radians(),
        aspect: 16. / 9.,
        near: 0.04,
        far: 4096.,
    };
    for height in [1080, 540, 1080] {
        pose.yaw += std::f32::consts::PI;
        // Even a slow debug build admits at least one whole tile per frame.
        for _ in 0..=441 {
            let frame = play.frame(pose, height);
            assert!(
                frame
                    .upload
                    .iter()
                    .map(|(_, v)| v.len() * size_of::<Patch>())
                    .sum::<usize>()
                    <= UPLOAD
            );
            assert!(frame.draw.iter().all(|&k| play.keep(k)));
            if frame.missing == 0 {
                break;
            }
        }
        let frame = play.frame(pose, height);
        assert_eq!(frame.missing, 0);
        assert_eq!(frame.levels.iter().sum::<usize>(), 416);
        assert!(frame.upload.is_empty());
    }
}

#[test]
fn tower_replaces_far_geometry_and_relights_after_neighbour_reentry() {
    use craftverse_engine::lighting::Lighting;
    let mut p = Play::new(42, true);
    let start = p.actor.body;
    let Block([x, y, z]) = start.origin().0;
    let pos = p.home;
    let check = |p: &Play| {
        let active = p.loaded.iter().flat_map(|&pos| {
            p.world
                .chunk(pos)
                .unwrap()
                .sections()
                .map(move |(y, _)| Section([pos.0, y, pos.1]))
        });
        let reference = Lighting::rebuild(&p.world, active).unwrap();
        assert!(reference == p.light);
    };
    let look = |p: &Play| Pose {
        origin: p.eye().try_into().unwrap(),
        yaw: 0.,
        pitch: -1.56,
        fov_y: 70f32.to_radians(),
        aspect: 16. / 9.,
        near: 0.04,
        far: 4096.,
    };
    let move_away = |p: &mut Play| {
        p.actor.body = p.game.actor.body(Block([x + SIDE * 3, y + 42, z])).unwrap();
        p.stream();
        let frame = p.frame(look(p), 1080);
        frame
            .upload
            .into_iter()
            .find(|(k, _)| *k == Key::Far(pos))
            .unwrap()
            .1
    };
    while p.stream() {}
    for _ in 0..40 {
        p.frame(look(&p), 1080);
    }
    for i in 0..20 {
        p.actor.body = p.game.actor.body(Block([x, y + i + 2, z])).unwrap();
        assert!(p.edit(0., -1.56, true, 8));
        let frame = p.frame(look(&p), 1080);
        assert!(frame.upload.iter().any(|(k, _)| matches!(k, Key::Near(_))));
    }
    let at_distance = |p: &mut Play, built: bool| {
        assert!(p.set_distance(2048));
        let mut horizon = std::mem::take(&mut p.landscape.horizon);
        // Reverse while loading, without waiting for the interrupted plans.
        for dx in [512, -1024, 1024] {
            horizon.advance(
                p,
                ChunkPos(pos.0 + dx, pos.1),
                UPLOAD,
                &mut Frame::default(),
            );
        }
        let mut settled = false;
        let mut mesh = Vec::new();
        for n in 1..=240 {
            let mut frame = Frame::default();
            horizon.advance(p, ChunkPos(pos.0 + 1024, pos.1), UPLOAD, &mut frame);
            for (k, data) in frame.upload {
                if matches!(k, Key::Horizon(..)) {
                    mesh.extend(data);
                }
            }
            if !mesh.is_empty() && horizon.settled() {
                assert_eq!(
                    mesh.iter()
                        .any(|q| q[0] == x as f32 && q[1] == (y + 19) as f32 && q[2] == z as f32),
                    built
                );
                eprintln!("tower built={built} update in {n} frames after reversal");
                settled = true;
                break;
            }
        }
        assert!(settled);
        p.landscape.horizon = horizon;
        assert_eq!(p.distance_stats()[4], 0);
    };
    let built = move_away(&mut p);
    at_distance(&mut p, true);
    assert!(
        built
            .iter()
            .any(|q| q[0] == x as f32 && q[1] == (y + 19) as f32 && q[2] == z as f32)
    );
    check(&p);
    p.actor.body = start;
    while p.stream() {}
    check(&p);
    for i in (0..20).rev() {
        p.actor.body = p.game.actor.body(Block([x, y + i + 2, z])).unwrap();
        assert!(p.edit(0., -1.56, false, 8));
        p.frame(look(&p), 1080);
    }
    check(&p);
    let removed = move_away(&mut p);
    at_distance(&mut p, false);
    p.close();
    assert_eq!(p.distance_stats()[3..], [0; 5]);
    assert!(!removed.iter().any(|q| q[1] >= (y + 19) as f32));
}

#[test]
fn distant_ruin_cells_match_the_detailed_mesh() {
    let (p, Block([x, y, z])) = Play::vault_fixture(true);
    for at in [Block([x, y, z]), Block([x - 3, y, z])] {
        let pos = at.into();
        assert!(p.fragments(pos).contains_key(&at));
        assert_eq!(p.distant(pos, 4).1, p.distant(pos, 1).1);
    }
}

/// Replay 20 windows/s at the actual 60 Hz movement rate with streaming and CPU mesh work.
#[test]
#[ignore = "wall clock, run in release mode"]
fn world_tick_budget() {
    use std::time::Instant;
    let mut p = Play::new(42, true);
    assert!(p.set_distance(2048) && p.set_budget(32768));
    let mut samples = [vec![], vec![], vec![], vec![]];
    let mut streamed = 0;
    for i in 0..300 {
        let start = Instant::now();
        for j in 0..3 {
            p.step(0., 0., 100., i < 100, false, i == 0 && j == 0);
        }
        let logic = start.elapsed().as_micros();
        streamed += usize::from(p.stream());
        let sim = start.elapsed().as_micros();
        let frame = p.frame(
            Pose {
                origin: p.eye().try_into().unwrap(),
                yaw: 0.,
                pitch: -0.32,
                fov_y: 70f32.to_radians(),
                aspect: 16. / 9.,
                near: 0.04,
                far: 32768.,
            },
            900,
        );
        std::hint::black_box(frame);
        let total = start.elapsed().as_micros();
        for (v, t) in samples
            .iter_mut()
            .zip([logic, sim - logic, total - sim, total])
        {
            v.push(t)
        }
    }
    assert!(streamed >= 25);
    assert_eq!(p.sim.cycles[&p.instance].tick, 900);
    let lod = p.distance_stats();
    assert_eq!((lod[1], lod[4], lod[5]), (2048, 0, 4));
    eprintln!(
        "chunks={streamed} eye={:?} lod={:?}",
        p.eye(),
        p.distance_stats()
    );
    for (label, mut v) in ["logic", "stream", "mesh", "total"]
        .into_iter()
        .zip(samples)
    {
        v.sort_unstable();
        assert!(v[296] < 50000, "{label} p99 {} us", v[296]);
        eprintln!(
            "{label} us p50={} p95={} p99={} max={} over50ms={}",
            v[150],
            v[284],
            v[296],
            v[299],
            v.iter().filter(|&&n| n > 50000).count()
        );
    }
}

#[test]
#[ignore = "wall clock, run in release mode"]
fn ocean_stream_budget() {
    use std::time::Instant;
    let mut p = Play::new(42, true);
    p.actor.body = p.game.actor.body(Block([36000, 8, 0])).unwrap();
    let mut times = vec![];
    while times.len() < 26 {
        let t = Instant::now();
        if !p.stream() {
            break;
        }
        let stream = t.elapsed().as_micros();
        let pose = Pose {
            origin: p.eye().try_into().unwrap(),
            yaw: 0.,
            pitch: -0.32,
            fov_y: 70f32.to_radians(),
            aspect: 16. / 9.,
            near: 0.04,
            far: 32768.,
        };
        std::hint::black_box(p.frame(pose, 900));
        let total = t.elapsed().as_micros();
        times.push((stream, total - stream, total));
    }
    assert_eq!(times.len(), 25);
    let underwater = Block([36000, -128, 0]);
    assert_eq!(
        p.world.get(underwater).unwrap(),
        Some(p.voxel(p.materials.liquid))
    );
    assert!(p.light.get(underwater).is_some());
    times.sort_unstable_by_key(|t| t.2);
    eprintln!(
        "ocean us p50={} p95={} max={}",
        times[12].2, times[23].2, times[24].2
    );
    assert!(times[24].2 < 50000);
    // Cross a chunk boundary, retiring five deep columns in one frame.
    p.actor.body = p.game.actor.body(Block([36016, 8, 0])).unwrap();
    let t = Instant::now();
    assert!(p.stream());
    let crossing = t.elapsed().as_micros();
    eprintln!("ocean crossing stream us {crossing}");
    assert!(crossing < 50000);
}
