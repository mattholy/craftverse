use super::*;
use craftverse_engine::mesh::{
    Face, FramePlan, Frustum, MeshCache, Pose, ViewPlanner, cull, screen_px,
};

pub type Patch = [f32; 9];
const UPLOAD: usize = 1024 * 1024;
const RANGE: i64 = 10;

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Near(Section),
    Far(ChunkPos),
}
#[derive(Default)]
pub struct Frame {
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
    cache: MeshCache,
    sizes: BTreeMap<Section, usize>,
    planner: ViewPlanner,
    dirty: BTreeSet<ChunkPos>,
    far: BTreeMap<ChunkPos, Tile>,
}

impl Default for Landscape {
    fn default() -> Self {
        Self {
            cache: MeshCache::new(),
            sizes: Default::default(),
            planner: ViewPlanner::new(UPLOAD),
            dirty: Default::default(),
            far: Default::default(),
        }
    }
}

impl Landscape {
    pub(super) fn changed(&mut self, p: ChunkPos) {
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            self.dirty.insert(ChunkPos(p.0 + dx, p.1 + dz));
        }
    }
    pub fn retained(&self, k: Key) -> bool {
        match k {
            Key::Near(s) => self.planner.is_resident(s),
            Key::Far(p) => self.far.contains_key(&p),
        }
    }
}

fn patch(min: [i64; 3], face: Face, span: [u32; 2], material: usize) -> Patch {
    let [_, r, g, b] = PALETTE[material].1.to_be_bytes().map(|n| n as f32 / 255.);
    let [x, y, z] = min.map(|a| a as f32);
    [
        x,
        y,
        z,
        face as u8 as f32,
        r,
        g,
        b,
        span[0] as f32,
        span[1] as f32,
    ]
}
fn cuboid(out: &mut Vec<Patch>, min: [i64; 3], size: [i64; 3], material: usize, terrain: bool) {
    for face in Face::ALL {
        if terrain && face == Face::NegY {
            continue;
        }
        let start = std::array::from_fn(|i| {
            if face.normal()[i] > 0 {
                min[i] + size[i] - 1
            } else {
                min[i]
            }
        });
        out.push(patch(
            start,
            face,
            face.plane().map(|i| size[i] as u32),
            material,
        ));
    }
}

fn stride(px: f32, last: Option<i64>) -> i64 {
    // Keep the previous sampling density around a transition.
    match last {
        Some(4) if px >= 125. => 4,
        Some(8) if (62. ..155.).contains(&px) => 8,
        Some(16) if px <= 76. => 16,
        _ if px >= 140. => 4,
        _ if px >= 69. => 8,
        _ => 16,
    }
}

impl Play {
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
                l.cache.ensure(s, chunk.revision(), data, neighbors, |b| {
                    self.world.get(b).ok().flatten()
                });
                let bytes = l.cache.quads(s).unwrap().len() * size_of::<Patch>();
                if bytes > 0 {
                    l.sizes.insert(s, bytes);
                }
            }
        }
        l.cache.retain(|s| l.sizes.contains_key(&s));
        l.planner.retain(|s| l.sizes.contains_key(&s));
    }

    fn distant(&self, pos: ChunkPos, step: i64) -> (Tile, Vec<Patch>) {
        let mut out = Vec::new();
        let mut low = i64::MAX;
        let mut high = i64::MIN;
        for dx in (0..SIDE).step_by(step as usize) {
            for dz in (0..SIDE).step_by(step as usize) {
                let (x, z) = (pos.0 * SIDE + dx, pos.1 * SIDE + dz);
                let c = self.generator.column(x + step / 2, z + step / 2);
                let top = c.water.unwrap_or(c.height);
                low = low.min(top);
                high = high.max(top + 1);
                let m = if c.water.is_some() {
                    WATER
                } else {
                    window::surface(c.surface)
                };
                cuboid(&mut out, [x, top - 64, z], [step, 65, step], m, true);
            }
        }
        for part in self.landmarks(pos) {
            high = high.max(part.min[1] + part.size[1]);
            cuboid(&mut out, part.min, part.size, part.material, false);
        }
        (
            Tile {
                step,
                min: (low - 64) as f32,
                max: high as f32,
            },
            out,
        )
    }

    pub fn keep(&self, key: Key) -> bool {
        self.landscape.retained(key)
    }

    pub fn frame(&mut self, pose: Pose, height: u32) -> Frame {
        self.refresh();
        let mut output = Frame::default();
        let l = &mut self.landscape;
        let visible = cull(pose, l.sizes.iter().map(|(&s, &size)| (s, size)));
        let FramePlan {
            draw,
            upload,
            upload_bytes,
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
                .map(|q| {
                    patch(
                        q.block.0,
                        q.face,
                        q.span,
                        q.surface.material.index() as usize,
                    )
                })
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
        l.far
            .retain(|p, _| (p.0 - center.0).abs().max((p.1 - center.1).abs()) <= RANGE);
        for dx in -RANGE..=RANGE {
            for dz in -RANGE..=RANGE {
                let pos = ChunkPos(center.0 + dx, center.1 + dz);
                if self.loaded.contains(&pos) && !pending.contains(&pos) {
                    continue;
                }
                candidates.push((dx * dx + dz * dz, pos));
            }
        }
        candidates.sort_unstable();
        let mut bytes = UPLOAD - upload_bytes;
        let mut work = 0;
        for (_, pos) in candidates {
            let x = (pos.0 * SIDE) as f32;
            let z = (pos.1 * SIDE) as f32;
            let distance = (x + 8. - pose.origin[0]).hypot(z + 8. - pose.origin[2]);
            let old = self.landscape.far.get(&pos).map(|t| t.step);
            let step = stride(screen_px(16., distance, height as f32, pose.fov_y), old);
            if old != Some(step) {
                // Replace a whole footprint in a single upload; retain its old coverage until then.
                if work < 12 && bytes >= 8192 {
                    let (tile, data) = self.distant(pos, step);
                    bytes -= data.len() * size_of::<Patch>();
                    output.upload.push((Key::Far(pos), data));
                    self.landscape.far.insert(pos, tile);
                    work += 1;
                } else {
                    output.missing += 1;
                }
            }
            if let Some(tile) = self.landscape.far.get(&pos) {
                output.levels[match tile.step {
                    4 => 0,
                    8 => 1,
                    _ => 2,
                }] += 1;
                if frustum.intersects_aabb([x, tile.min, z], [x + 16., tile.max, z + 16.]) {
                    output.draw.push(Key::Far(pos));
                }
            }
        }
        output
    }
}

#[test]
fn whole_footprints_survive_level_changes_and_settle() {
    let mut play = Play::spawn(0, true, true);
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
        for _ in 0..45 {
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
