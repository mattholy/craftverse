//! Discardable samples. One cache belongs to one Play and one dimension.
//! It never feeds the collision window, generator journal, or player snapshot.
mod cavern;
mod pages;
mod surface;
use super::*;

/// A 16 x 16 surface tile spans side * 16 metres. Measure its sample
/// footprint with the actual projection. Keep all azimuths resident so
/// turning the camera never cancels a generation. Quantize by a chunk for
/// motion stability and reserve the tightest error for narrow ridgelines.
#[derive(Clone, Copy, Default, PartialEq)]
struct Projection {
    focal: u32,
}

impl Projection {
    fn new(height: u32, fov_y: f32) -> Self {
        Self {
            focal: screen_px(1., 1., height as f32, fov_y).round() as u32,
        }
    }
    fn reach(self, detail: i64, budget: usize, radius: i64) -> f32 {
        // In reduced modes the priority is a complete fallback, even on the
        // smallest manual budget. Bound work for extreme custom distances.
        if detail < 4 || budget < 8192 * 1024 {
            return (detail * SIDE) as f32;
        }
        let (pixels, limit) = match budget / 1024 {
            8192 => (12., 68.),
            16384 => (8., 104.),
            32768 => (8., 132.),
            65536 => (7., 188.),
            _ => (6., 264.),
        };
        let rings = radius.ilog2() as f32;
        (self.focal as f32 / pixels)
            .min(limit * (8. / rings).sqrt())
            .max(64.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cell {
    x: i64,
    z: i64,
    side: i64,
}

impl Cell {
    fn distances(self, ChunkPos(x, z): ChunkPos) -> (i64, i64) {
        let dx = (self.x - x).max(x - self.x - self.side + 1);
        let dz = (self.z - z).max(z - self.z - self.side + 1);
        (dx.max(dz).max(0), dx.max(dz) + self.side - 1)
    }
    fn distance(self, ChunkPos(x, z): ChunkPos) -> f32 {
        let dx = (self.x - x - 1).max(x - self.x - self.side).max(0);
        let dz = (self.z - z - 1).max(z - self.z - self.side).max(0);
        ((dx * dx + dz * dz) as f32).sqrt() * SIDE as f32
    }
    fn contains(self, ChunkPos(x, z): ChunkPos) -> bool {
        (self.x..self.x + self.side).contains(&x) && (self.z..self.z + self.side).contains(&z)
    }
    fn visit(
        self,
        center: ChunkPos,
        radius: i64,
        reach: f32,
        exact: &BTreeSet<ChunkPos>,
        out: &mut Vec<Self>,
    ) {
        let (near, far) = self.distances(center);
        if near > radius || far <= RANGE {
            return;
        }
        // Never paint a height field across an edited chunk or the inner mesh.
        let edited = || {
            exact
                .range(ChunkPos(self.x, i64::MIN)..ChunkPos(self.x + self.side, i64::MIN))
                .any(|&p| self.contains(p))
        };
        if self.side > 1
            && (near <= RANGE + 2 || self.distance(center) < reach * self.side as f32 || edited())
        {
            let side = self.side / 2;
            for x in [self.x, self.x + side] {
                for z in [self.z, self.z + side] {
                    Self { x, z, side }.visit(center, radius, reach, exact, out);
                }
            }
        } else {
            out.push(self);
        }
    }
}

fn plan(center: ChunkPos, radius: i64, reach: f32, exact: &BTreeSet<ChunkPos>) -> Vec<Cell> {
    let mut out = vec![];
    let root = 1 << radius.ilog2();
    let range = |n: i64| (n - radius).div_euclid(root)..=(n + radius).div_euclid(root);
    for i in range(center.0) {
        for j in range(center.1) {
            Cell {
                x: i * root,
                z: j * root,
                side: root,
            }
            .visit(center, radius, reach, exact, &mut out);
        }
    }
    out
}

#[derive(Default)]
pub(super) struct Horizon {
    cache: BTreeMap<Cell, Vec<Patch>>,
    queue: Vec<Cell>,
    target: Option<ChunkPos>,
    requested: i64,
    budget: usize,
    radius: i64,
    detail: i64,
    bytes: usize,
    pending: bool,
    front: i64,
    visible: Option<ChunkPos>,
    uploaded: usize,
    pages: pages::Pages,
    projection: Projection,
    preview: bool,
    reduced_at: Option<ChunkPos>,
    refinement: u8,
}

impl Horizon {
    pub(super) fn visible_center(&self) -> Option<ChunkPos> {
        self.visible.filter(|_| self.front > 0)
    }
    #[cfg(test)]
    pub(super) fn settled(&self) -> bool {
        !self.pending
    }
    pub(super) fn keep(&self, page: usize) -> bool {
        self.pages.keep(page)
    }
    pub(super) fn edited(&mut self, pos: ChunkPos) {
        self.cache.retain(|c, mesh| {
            if c.contains(pos) {
                self.bytes -= mesh.len() * size_of::<Patch>();
                self.pages.changed(*c);
                false
            } else {
                true
            }
        });
        if self.target.is_some_and(|p| {
            let d = (p.0 - pos.0).abs().max((p.1 - pos.1).abs());
            d > RANGE && d <= self.radius * 2
        }) {
            self.queue.clear();
            self.target = None;
        }
    }
    fn prepare(&mut self, play: &Play, center: ChunkPos) {
        self.target = Some(center);
        self.pages.cancel();
        self.pending = true;
        let reach = self.projection.reach(self.detail, self.budget, self.radius)
            * (1. - f32::from(self.refinement) / 8.);
        // One cavern footprint carries several stories of rock and liquid.
        // Space the subdivision rings farther apart in resolution, keeping
        // the full viewing distance and all vertical intervals.
        let reach = if play.algorithm == Algorithm::Cavern {
            reach * 0.5
        } else {
            reach
        };
        // Keep the requested radius fully opaque. A 1/8 outer band fades
        // into the sky. No need to sample the corners outside that circle.
        let edge = self.radius + self.radius / 8;
        let exact = play
            .window
            .journal
            .keys()
            .copied()
            .chain(play.fixed_landmarks())
            .collect();
        let mut cells = plan(center, edge, reach, &exact);
        cells.retain(|c| c.distance(center) <= (edge * SIDE) as f32);
        let mut previous = std::mem::take(&mut self.cache);
        self.queue.clear();
        self.bytes = 0;
        while let Some(c) = cells.pop() {
            // Hold a previous subdivision in a half-cell band on the return trip.
            // Keep isolated summits narrow even in the outermost tier.
            let side = c.side / 2;
            let margin = if self.detail == 4 && self.budget >= 64 * 1024 * 1024 {
                side
            } else {
                0
            };
            if side > 0
                && ((c.distance(center) < (reach + SIDE as f32 / 2.) * c.side as f32
                    && previous.contains_key(&Cell { side, ..c }))
                    || (c.side > 2
                        && (c.side > 16
                            || c.distance(center)
                                < (self.projection.focal as f32 / 2.) * c.side as f32)
                        && play.is_terrain()
                        && play
                            .generator
                            .summit_in(
                                [(c.x - margin) * SIDE, (c.z - margin) * SIDE],
                                (c.side + margin * 2) * SIDE,
                            )
                            .is_some()))
            {
                for x in [c.x, c.x + side] {
                    for z in [c.z, c.z + side] {
                        cells.push(Cell { x, z, side });
                    }
                }
            } else if let Some(data) = previous.remove(&c) {
                self.bytes += data.len() * size_of::<Patch>();
                self.cache.insert(c, data);
            } else {
                self.pages.changed(c);
                self.queue.push(c);
            }
        }
        for c in previous.keys() {
            self.pages.changed(*c);
        }
        self.queue
            .sort_unstable_by_key(|c| std::cmp::Reverse(c.distances(center).0));
    }
    #[cfg(test)]
    pub(super) fn advance(
        &mut self,
        play: &Play,
        center: ChunkPos,
        bytes: usize,
        frame: &mut Frame,
    ) {
        self.advance_sliced(play, center, bytes, frame, None)
    }
    pub(super) fn advance_sliced(
        &mut self,
        play: &Play,
        center: ChunkPos,
        bytes: usize,
        frame: &mut Frame,
        view: Option<(&MeshSlice, Pose, u32)>,
    ) {
        if play.distance == 0 {
            if self.requested > 0 {
                *self = Self::default();
            }
            return;
        }
        let projection = view.map_or_else(
            || Projection::new(1080, 70f32.to_radians()),
            |(_, pose, height)| Projection::new(height, pose.fov_y),
        );
        let retry = self
            .reduced_at
            .is_some_and(|p| (center.0 - p.0).abs().max((center.1 - p.1).abs()) > RANGE);
        if retry
            || (self.requested, self.budget, self.projection)
                != (play.distance, play.horizon_budget, projection)
        {
            self.refinement = 0;
            self.reduced_at = None;
            self.requested = play.distance;
            self.radius = play.distance;
            self.projection = projection;
            self.preview = self.front == 0 && play.horizon_budget >= 8192 * 1024;
            let detail = if self.preview { 3 } else { 4 };
            if self.detail != detail || self.budget != play.horizon_budget {
                self.cache.clear();
                self.pages.reset_mesh();
            }
            self.budget = play.horizon_budget;
            self.detail = detail;
            self.target = None;
        }
        if self.radius == 0 {
            return;
        }
        if self.target != Some(center) {
            self.prepare(play, center)
        }
        // One generation at a time. A reversal cancels unstarted work. Keep
        // drawing the complete old mesh until the new generation fits a frame.
        if self.pending {
            // Cap expensive column sampling as well as upload traffic per frame.
            for _ in 0..if self.detail == 4 { 64 } else { 72 } {
                if view.is_some_and(|(slice, ..)| slice.expired()) {
                    break;
                }
                let Some(c) = self.queue.pop() else { break };
                let data = play.proxy(c, self.detail);
                self.bytes += data.len() * size_of::<Patch>();
                self.cache.insert(c, data);
                if self.bytes > self.budget {
                    break;
                }
            }
            if self.bytes > self.budget {
                self.preview = false;
                self.reduced_at = Some(center);
                if self.detail == 4 && self.budget >= 8192 * 1024 && self.refinement < 2 {
                    // Keep the fine grid and cached cells. Coarsen only the
                    // outer part of each ring before dropping a whole tier.
                    self.refinement += 1;
                    self.target = None;
                    self.queue.clear();
                    return self.draw(view, frame);
                }
                self.refinement = 0;
                if self.detail > 1 {
                    self.detail = match self.detail {
                        4 => 3,
                        3 => 2,
                        _ => 1,
                    };
                } else {
                    self.radius /= 2;
                }
                self.target = None;
                self.cache.clear();
                self.pages.reset_mesh();
                self.queue.clear();
                self.bytes = 0;
                if self.radius <= RANGE {
                    self.radius = 0;
                    self.front = 0;
                    self.pages = pages::Pages::default();
                    self.uploaded = 0;
                    self.pending = false;
                }
            } else if self.queue.is_empty() && self.pages.upload(&self.cache, bytes, frame) {
                self.visible = Some(center);
                self.uploaded = self.bytes;
                self.front = if self.uploaded > 0 { self.radius } else { 0 };
                self.pending = self.preview;
                if self.preview {
                    // Publish a cheap complete skyline first, then refine.
                    self.preview = false;
                    self.detail = 4;
                    self.target = None;
                    self.cache.clear();
                    self.pages.reset_mesh();
                    self.bytes = 0;
                }
            }
        }
        self.draw(view, frame);
    }

    fn draw(&self, view: Option<(&MeshSlice, Pose, u32)>, frame: &mut Frame) {
        frame.horizon_m = (self.front * SIDE) as f32;
        let frustum = view.map(|(_, pose, _)| {
            Frustum::from_pose(Pose {
                // The reverse-Z shader has no finite far clip. A previous bank
                // can be much larger than the new request during a transition.
                far: f32::INFINITY,
                ..pose
            })
        });
        self.pages.draw(frustum.as_ref(), frame);
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn set_budget(&mut self, kib: u32) -> bool {
        if !matches!(kib, 64 | 192 | 768 | 8192 | 16384 | 32768 | 65536 | 131072) {
            return false;
        }
        self.horizon_budget = kib as usize * 1024;
        true
    }
    pub fn distance_stats(&self) -> Vec<u32> {
        let h = &self.landscape.horizon;
        let ready = h.cache.len();
        let total = ready + h.queue.len();
        vec![
            self.distance as u32,
            h.front as u32,
            self.horizon_budget as u32,
            h.bytes as u32,
            (h.queue.len() + usize::from(h.pending)) as u32,
            h.detail as u32,
            (ready * 100 / total.max(1)) as u32,
            h.uploaded as u32,
        ]
    }
    pub fn set_distance(&mut self, radius: u32) -> bool {
        if !matches!(radius, 0 | 64 | 128 | 256 | 512 | 1024 | 2048 | 4096) {
            return false;
        }
        self.distance = i64::from(radius);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn higher_resolution_and_narrower_projection_refine_the_same_target() {
        let target = ChunkPos(750, 0);
        let pitch = |height, fov: f32| {
            let reach = Projection::new(height, fov.to_radians()).reach(4, 128 << 20, 2048);
            plan(ChunkPos(0, 0), 2048, reach, &BTreeSet::new())
                .into_iter()
                .find(|c| c.contains(target))
                .unwrap()
                .side
        };
        assert!(pitch(2160, 70.) < pitch(1080, 70.));
        assert!(pitch(1080, 30.) < pitch(1080, 70.));
    }

    #[test]
    fn low_keeps_the_one_kilometre_peak_within_two_pixels() {
        let mut p = Play::new(14, true);
        assert!(p.set_budget(16384) && p.set_distance(64));
        let mut h = Horizon {
            detail: 4,
            radius: p.distance,
            budget: p.horizon_budget,
            projection: Projection::new(1080, 70f32.to_radians()),
            ..Default::default()
        };
        let [x, z] = p.generator.range_plan(2, 0).unwrap().summit;
        let end = ChunkPos(x.div_euclid(SIDE), z.div_euclid(SIDE));
        h.prepare(&p, ChunkPos((x - 1000).div_euclid(SIDE), end.1));
        let cell = *h.queue.iter().find(|c| c.contains(end)).unwrap();
        assert!(cell.side as f32 * h.projection.focal as f32 / 1000. <= 2.);
        let top = p.generator.column(x, z).height as f32;
        assert!(p.proxy(cell, 4).iter().any(|q| q[1] == top));
        assert!(!p.loaded.contains(&end));
    }

    #[test]
    fn cine_draws_the_true_summit_beyond_32_km_and_keeps_it_out_of_physics() {
        let mut p = Play::new(14, true);
        assert!(p.set_budget(131072) && p.set_distance(2048));
        let center = ChunkPos(5487i64.div_euclid(SIDE), (-20826i64).div_euclid(SIDE));
        let mut h = Horizon {
            detail: 4,
            radius: p.distance,
            budget: p.horizon_budget,
            projection: Projection::new(2160, 70f32.to_radians()),
            ..Default::default()
        };
        h.prepare(&p, center);
        let end = ChunkPos(21894 / SIDE, 7324 / SIDE);
        let c = *h.queue.iter().find(|c| c.contains(end)).unwrap();
        assert!(c.side <= 16);
        let mesh = p.proxy(c, 4);
        assert!(mesh.iter().any(|q| q[1] == 2428. && q[7] <= 16.));
        h.cache.insert(c, mesh);
        h.front = p.distance;
        let mut frame = Frame::default();
        assert!(h.pages.upload(&h.cache, UPLOAD, &mut frame));
        let pose = Pose {
            origin: [5487.5, 2578.62, -20825.5],
            yaw: 1.0425,
            pitch: 0.,
            fov_y: 70f32.to_radians(),
            aspect: 16. / 9.,
            near: 0.04,
            far: 4096.,
        };
        h.draw(Some((&MeshSlice::begin(), pose, 2160)), &mut frame);
        assert_eq!(frame.draw.len(), 1);
        assert!(frame.horizon_m > 32582.);
        assert!(!p.loaded.contains(&end));
    }

    #[test]
    fn near_horizon_preserves_plant_positions_and_seals_cliffs() {
        let p = Play::new(42, true);
        let plants = |mesh: Vec<Patch>| {
            mesh.into_iter()
                .filter(|q| q[3] >= 17. * 16384.)
                .collect::<Vec<_>>()
        };
        let mut seen = 0;
        for i in 0..4 {
            let pos = ChunkPos(213 + i, -669);
            if !p.fragments(pos).is_empty() {
                continue;
            }
            let near = plants(p.distant(pos, 0).1);
            let far = plants(p.proxy(
                Cell {
                    x: pos.0,
                    z: pos.1,
                    side: 1,
                },
                4,
            ));
            seen += near.len();
            assert_eq!(near, far);
        }
        assert!(seen > 0);
        let high = p.proxy(
            Cell {
                x: 1052,
                z: 315,
                side: 1,
            },
            4,
        );
        assert!(high.iter().any(|q| q[1] > 2400. && q[8] > 2400.));
        for q in high.iter().filter(|q| q[8] > 64.) {
            assert!(q[1] + 1. <= q[8]);
        }
    }

    #[test]
    fn stepped_columns_cover_the_footprint_and_respect_budget() {
        let mut p = Play::new(42, true);
        let cell = Cell {
            x: -100,
            z: -64,
            side: 4,
        };
        // Count terrain footprints alone. Short interior walls are now
        // indistinguishable from landmark boxes by height.
        let landmarks = std::mem::take(&mut p.game.landmarks);
        let a = p.proxy(cell, 4);
        p.game.landmarks = landmarks;
        let mut area = 0;
        for q in &a {
            assert!(q[3] < 0.);
            assert_eq!(q[7] % 4., 0.);
            assert_eq!(q[1].fract(), 0.);
            area += q[7] as i64 * ((-q[3] as i64 - 1) / 2048 + 1);
        }
        assert_eq!(area, (cell.side * SIDE).pow(2));
        let mut h = Horizon::default();
        for radius in [256, 4096] {
            p.set_distance(radius);
            for _ in 0..240 {
                h.advance(&p, p.home, UPLOAD, &mut Frame::default());
                if !h.pending {
                    break;
                }
            }
            assert_eq!((h.front, h.detail), (i64::from(radius), 4));
            assert!(h.uploaded <= p.horizon_budget);
            assert!(h.cache.iter().any(|(k, v)| {
                k.side >= 4
                    && v.iter()
                        .any(|q| q[3] < 0. && q[8] < 32. && q[7] < k.side as f32)
            }));
        }
    }

    #[test]
    fn cold_summit_matches_detailed_landing() {
        let mut p = Play::new(14, true);
        p.actor.body = p.game.actor.body(Block([5487, 2577, -20826])).unwrap();
        let Block([x, y, z]) = p.actor.body.origin().0;
        assert_eq!(p.generator.column(x, z).height + 1, y);
        let [u, v] = p.generator.range_plan(2, 0).unwrap().summit;
        assert_eq!([u, v], [21894, 7324]);
        let target = p.generator.column(u, v);
        assert_eq!(target.height, 2428);
        assert_eq!(target.surface, Material::Snow);
        let (dx, dz) = ((u - x) as f64, (v - z) as f64);
        let length = dx.hypot(dz);
        assert!((32000.0..32768.).contains(&length));
        let mut low = y;
        for m in 1..length as i64 {
            let f = m as f64 / length;
            let h = p
                .generator
                .column(x + (f * dx).round() as i64, z + (f * dz).round() as i64)
                .height;
            if m < 4000 {
                low = low.min(h);
            }
            assert!((h as f64) < y as f64 + 0.62 + (target.height as f64 - y as f64 - 0.62) * f);
        }
        assert!(y - low > 1000);
        p.set_distance(2048);
        let end = ChunkPos(u.div_euclid(SIDE), v.div_euclid(SIDE));
        let mut h = Horizon::default();
        for fraction in [0., 0.5, 0.9, 0.97] {
            let center = ChunkPos(
                (x + (fraction * dx) as i64).div_euclid(SIDE),
                (z + (fraction * dz) as i64).div_euclid(SIDE),
            );
            for _ in 0..240 {
                h.advance(&p, center, UPLOAD, &mut Frame::default());
                if !h.pending {
                    break;
                }
            }
            assert_eq!(h.front, 2048);
            if fraction == 0.0 {
                assert_eq!(h.detail, 4);
            }
            let (cell, mesh) = h.cache.iter().find(|(c, _)| c.contains(end)).unwrap();
            eprintln!("fraction={fraction} cell={cell:?} patches={}", mesh.len());
            assert!(mesh.iter().any(|q| q[1] == target.height as f32));
            assert!(!p.loaded.contains(&end));
        }
        p.actor.body = p.game.actor.body(Block([u, target.height + 1, v])).unwrap();
        while p.stream() {}
        assert_eq!(
            p.pick(0., -1.56).unwrap().block,
            Block([u, target.height, v])
        );
    }
    #[test]
    fn partition_covers_negative_seams_and_splits_edited_ancestors() {
        let center = ChunkPos(-123, 41);
        let edit = ChunkPos(-221, 117);
        let journal = BTreeSet::from([edit]);
        let cells = plan(center, 128, 64., &journal);
        assert!(cells.iter().any(|c| c.side == 1 && c.contains(edit)));
        let mut covered = BTreeSet::new();
        for c in cells {
            for x in c.x..c.x + c.side {
                for z in c.z..c.z + c.side {
                    assert!(covered.insert((x - center.0, z - center.1)))
                }
            }
        }
        for x in -128i64..=128 {
            for z in -128i64..=128 {
                assert_eq!(covered.contains(&(x, z)), x.abs().max(z.abs()) > RANGE);
            }
        }
    }
    #[test]
    fn replacement_is_atomic_and_never_changes_either_root() {
        let selection = ecology::tests::selection();
        for mut p in [
            Play::new(42, true),
            Play::open(42, true, &selection.to_string()).unwrap(),
        ] {
            let state = (p.player(), p.items(), p.pressure());
            let mut h = Horizon::default();
            assert!(!p.set_distance(1) && !p.set_budget(u32::MAX));
            for (radius, budget) in [(256, 768), (4096, 768), (4096, 64), (128, 768), (0, 768)] {
                p.set_distance(radius);
                p.set_budget(budget);
                let old = h.front;
                for dx in [100, -200, 0] {
                    h.advance(
                        &p,
                        ChunkPos(p.home.0 + dx, p.home.1),
                        0,
                        &mut Frame::default(),
                    );
                    if radius != 0 {
                        assert_eq!(old, h.front);
                    }
                }
                for _ in 0..500 {
                    h.advance(&p, p.home, UPLOAD, &mut Frame::default());
                    if !h.pending {
                        break;
                    }
                }
                eprintln!(
                    "{radius}/{budget} front={} detail={} bytes={}",
                    h.front, h.detail, h.uploaded
                );
                assert!(!h.pending && h.uploaded <= p.horizon_budget);
                if budget == 768 {
                    assert_eq!(h.front, i64::from(radius));
                } else {
                    assert!(h.detail < 4);
                }
                assert_eq!((p.player(), p.items(), p.pressure()), state);
            }
        }
    }
    #[test]
    fn both_roots_preserve_disconnected_parts_and_open_spans() {
        use serde_json::{Value, json};
        let selection = ecology::tests::selection();
        for (mut p, id) in [
            (Play::new(42, true), "craftverse:block:stone"),
            (
                Play::open(42, true, &selection.to_string()).unwrap(),
                "shoal:block:crust",
            ),
        ] {
            let parts: Value = json!([
                [[-5, 4, 0], [2, 6, 2], id],
                [[3, 4, 0], [2, 6, 2], id],
                [[-5, 10, 0], [10, 1, 2], id],
                [[0, 12, 0], [1, 5, 1], id],
                [[-3, 17, -3], [7, 2, 7], id],
                [[3, 25, 2], [2, 1, 2], id]
            ]);
            p.game.landmarks =
                serde_json::from_value(json!([{"chunk":[12,0],"parts":parts}])).unwrap();
            let pos = ChunkPos(p.home.0 + 12, p.home.1);
            let observer = ChunkPos(pos.0 - 2000, pos.1);
            let cell = plan(observer, 2048, 64., &p.fixed_landmarks().collect())
                .into_iter()
                .find(|c| c.contains(pos))
                .unwrap();
            assert_eq!(cell.side, 1);
            let mut mesh = p.proxy(cell, 4);
            // Compare 2x2x2 occupied-voxel decimation with the full generated
            // silhouette. It widens one-block spans, so retain the box proxies.
            let sections = p.sections(pos, &p.columns(pos));
            let [x, y, z] = p.landmarks(pos)[0].min;
            let mut exact = BTreeSet::new();
            let mut coarse = BTreeSet::new();
            for i in 0..10 {
                for j in 0..24 {
                    for k in -3..4 {
                        let (sec, local) = Block([x + i, y + j, z + k]).split();
                        if sections.get(&sec.0[1]).and_then(|s| s.get(local)).is_some() {
                            exact.insert((i, j));
                            coarse.insert((i / 2, j / 2));
                        }
                    }
                }
            }
            assert!(
                exact.contains(&(5, 6)) && exact.contains(&(5, 13)) && exact.contains(&(9, 21))
            );
            assert!(!exact.contains(&(5, 4)));
            assert!(coarse.len() * 4 > exact.len());
            let mut model = vec![];
            for part in p.landmarks(pos) {
                cuboid(
                    &mut model,
                    part.min,
                    part.size,
                    p.materials.entries[part.material].render(),
                );
            }
            assert_eq!(model.len(), 6);
            assert_eq!(mesh.split_off(mesh.len() - 6), model);
        }
    }
}
