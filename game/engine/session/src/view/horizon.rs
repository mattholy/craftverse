//! Discardable samples. One cache belongs to one Play and one dimension.
//! It never feeds the collision window, generator journal, or player snapshot.
use super::*;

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
    fn contains(self, ChunkPos(x, z): ChunkPos) -> bool {
        (self.x..self.x + self.side).contains(&x) && (self.z..self.z + self.side).contains(&z)
    }
    fn visit(
        self,
        center: ChunkPos,
        radius: i64,
        detail: i64,
        edits: &window::Journal,
        out: &mut Vec<Self>,
    ) {
        let (near, far) = self.distances(center);
        if near > radius || far <= RANGE {
            return;
        }
        // Never paint a height field across an edited chunk or the inner mesh.
        let edited = || {
            edits
                .range(ChunkPos(self.x, i64::MIN)..ChunkPos(self.x + self.side, i64::MIN))
                .any(|(&p, _)| self.contains(p))
        };
        if self.side > 1 && (near <= RANGE + detail || near < detail * self.side || edited()) {
            let side = self.side / 2;
            for x in [self.x, self.x + side] {
                for z in [self.z, self.z + side] {
                    Self { x, z, side }.visit(center, radius, detail, edits, out);
                }
            }
        } else {
            out.push(self);
        }
    }
}

fn plan(center: ChunkPos, radius: i64, detail: i64, edits: &window::Journal) -> Vec<Cell> {
    let mut out = vec![];
    let range = |n: i64| (n - radius).div_euclid(radius)..=(n + radius).div_euclid(radius);
    for i in range(center.0) {
        for j in range(center.1) {
            Cell {
                x: i * radius,
                z: j * radius,
                side: radius,
            }
            .visit(center, radius, detail, edits, &mut out);
        }
    }
    out
}

impl Play {
    fn proxy(&self, c: Cell, detail: i64) -> Vec<Patch> {
        if c.side == 1 {
            let p = ChunkPos(c.x, c.z);
            // At the seam share the whole per-block path, including plant
            // models, shadows and tree anchors. Edited chunks stay exact.
            let step = if self.window.journal.contains_key(&p) {
                1
            } else if detail == 4 {
                0
            } else {
                16
            };
            return self.distant(p, step).1;
        }
        let span = c.side * SIDE;
        let x = c.x * SIDE;
        let z = c.z * SIDE;

        let sampler = self.sampler();
        let mut out = Vec::new();
        // Sample one real column per footprint. Every cap is horizontal and
        // the walls have integer coordinates even across different LODs.
        let divisions = match detail {
            4 if c.side == 2 || self.horizon_budget >= 32 * 1024 * 1024 => 16,
            4 => 8,
            3 => 4,
            _ => 2,
        };
        let step = span / divisions;
        let min_depth = (step * 6).clamp(96, 4096);
        let mut plants = Vec::new();
        for i in 0..divisions {
            let mut last = None;
            for j in 0..divisions {
                let (a, b) = (x + i * step, z + j * step);
                let center = [a + step / 2, b + step / 2];
                let [u, v] = if self.instance == self.start_id {
                    self.generator.summit_in([a, b], step).unwrap_or(center)
                } else {
                    center
                };
                let col = self.column_data(sampler.as_ref(), u, v);
                if col[0] == i32::MIN {
                    last = None;
                    continue;
                }
                let top = i64::from(col[1]);
                let material = self.materials.entries
                    [if col[1] > col[0] { col[6] } else { col[2] } as usize]
                    .render();
                // Depth must cover the adjoining lower sample even at a
                // tier boundary on a cliff. Do not bridge floating islands.
                let depth = if self.instance == self.start_id {
                    min_depth.max(top + 1)
                } else {
                    min_depth
                };
                if detail == 4 && step <= 2 && col[3] >= 0 {
                    ground_cover(
                        &mut plants,
                        [u, top + 1, v],
                        &self.materials.entries[col[3] as usize],
                    );
                }
                // Merge runs only when both the material and elevation match.
                if let Some((h, m, start)) = last
                    && (top, material) == (h, m)
                {
                    out.pop();
                    cuboid(
                        &mut out,
                        [a, top - depth + 1, start],
                        [step, depth, b + step - start],
                        material,
                    );
                } else {
                    cuboid(
                        &mut out,
                        [a, top - depth + 1, b],
                        [step, depth, step],
                        material,
                    );
                    last = Some((top, material, b));
                }
            }
        }
        // Keep the run merger independent of scatter order.
        out.append(&mut plants);
        // Preserve the real silhouettes beyond the single-chunk ring. Select
        // fewer source chunks per footprint as their screen coverage shrinks.
        let dense = detail == 4 && self.horizon_budget >= 32 * 1024 * 1024;
        if detail >= 3 && c.side <= if dense { 16 } else { 8 } {
            for i in 0..c.side {
                for j in 0..c.side {
                    let pos = ChunkPos(c.x + i, c.z + j);
                    if !self
                        .generator
                        .draw(947, pos.0, pos.1)
                        .is_multiple_of(if dense {
                            (c.side / 4).max(1) as u64
                        } else if c.side == 8 {
                            8
                        } else {
                            (c.side / 2).max(1) as u64
                        })
                    {
                        continue;
                    }
                    for part in self.landmark_lod(pos, c.side >= 4, step) {
                        cuboid(
                            &mut out,
                            part.min,
                            part.size,
                            self.materials.entries[part.material].render(),
                        );
                    }
                }
            }
        }
        out
    }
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
    bank: bool,
    pages: usize,
    staged: usize,
    next_page: usize,
}

impl Horizon {
    pub(super) fn visible_center(&self) -> Option<ChunkPos> {
        self.visible.filter(|_| self.pages > 0)
    }
    #[cfg(test)]
    pub(super) fn settled(&self) -> bool {
        !self.pending
    }
    pub(super) fn keep(&self, bank: bool, page: usize) -> bool {
        page < if bank == self.bank {
            self.pages
        } else {
            self.next_page
        }
    }
    pub(super) fn edited(&mut self, pos: ChunkPos) {
        self.cache.retain(|c, _| !c.contains(pos));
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
        self.staged = 0;
        self.next_page = 0;
        self.pending = true;
        let mut cells = plan(center, self.radius, self.detail, &play.window.journal);
        let mut previous = std::mem::take(&mut self.cache);
        self.queue.clear();
        self.bytes = 0;
        while let Some(c) = cells.pop() {
            // Hold a previous subdivision in a half-cell band on the return trip.
            // Keep isolated summits narrow even in the outermost tier.
            let side = c.side / 2;
            if side > 0
                && ((c.distances(center).0 < self.detail * c.side + side
                    && previous.contains_key(&Cell { side, ..c }))
                    || (c.side > 16
                        && play.instance == play.start_id
                        && play
                            .generator
                            .summit_in([c.x * SIDE, c.z * SIDE], c.side * SIDE)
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
                self.queue.push(c);
            }
        }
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
        slice: Option<&MeshSlice>,
    ) {
        if play.distance == 0 {
            if self.requested > 0 {
                *self = Self::default();
            }
            return;
        }
        if (self.requested, self.budget) != (play.distance, play.horizon_budget) {
            self.requested = play.distance;
            self.radius = play.distance;

            // Rebuild reduced tiles when the user restores the budget. The
            // old complete GPU generation stays visible until the swap.
            if self.detail != 4 || self.budget != play.horizon_budget {
                self.cache.clear();
            }
            self.budget = play.horizon_budget;
            self.detail = 4;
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
                if slice.is_some_and(MeshSlice::expired) {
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
                self.queue.clear();
                self.bytes = 0;
                if self.radius <= RANGE {
                    self.radius = 0;
                    self.front = 0;
                    self.pages = 0;
                    self.uploaded = 0;
                    self.pending = false;
                }
            } else if self.queue.is_empty() {
                // Stream pages to the inactive bank. A frame can never expose
                // half a terrain rebuild, even after reversing direction.
                let capacity = bytes / size_of::<Patch>();
                if self.staged < self.bytes && capacity > 0 {
                    let page: Vec<_> = self
                        .cache
                        .values()
                        .flatten()
                        .skip(self.staged / size_of::<Patch>())
                        .take(capacity)
                        .copied()
                        .collect();
                    self.staged += page.len() * size_of::<Patch>();
                    frame
                        .upload
                        .push((Key::Horizon(!self.bank, self.next_page), page));
                    self.next_page += 1;
                }
                if self.staged == self.bytes {
                    self.visible = Some(center);
                    self.bank = !self.bank;
                    self.pages = std::mem::take(&mut self.next_page);
                    self.pending = false;
                    self.uploaded = self.bytes;
                    self.front = if self.pages > 0 { self.radius } else { 0 };
                }
            }
        }
        for page in 0..self.pages {
            frame.draw.push(Key::Horizon(self.bank, page));
        }
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn set_budget(&mut self, kib: u32) -> bool {
        if !matches!(kib, 64 | 192 | 768 | 8192 | 32768) {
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
        if !matches!(radius, 0 | 128 | 256 | 512 | 1024 | 2048 | 4096) {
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
        let a = p.proxy(cell, 4);
        let mut area = 0;
        for q in &a {
            assert!(q[3] < 0.);
            if q[8] < 32. {
                continue;
            }
            assert_eq!(q[7], 4.);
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
            assert!(
                h.cache
                    .iter()
                    .any(|(k, v)| k.side >= 4 && v.iter().any(|q| q[3] < 0. && q[8] < 32.))
            );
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
            eprintln!(
                "fraction={fraction} cell={cell:?} y={:?}",
                mesh.iter().map(|q| q[1]).collect::<Vec<_>>()
            );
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
        let journal = window::Journal::from([(edit, Default::default())]);
        let cells = plan(center, 128, 4, &journal);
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
            (Play::new(42, true), "craftverse:stone"),
            (
                Play::open(42, true, &selection.to_string()).unwrap(),
                "shoal:crust",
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
            let cell = plan(p.home, 128, 4, &p.window.journal)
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
