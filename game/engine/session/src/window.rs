#[cfg(test)]
mod deep_tests;
mod relief;
use super::*;
use craftverse_engine::{
    streaming::{Budget, Radii, Subscriptions, View},
    terrain::dimensions::Scope,
    world::{Cell, Phase, VOLUME},
};

const RADIUS: u16 = 2;
const GEOLOGY_STEP: u64 = 12;
const COUNT: usize = (2 * RADIUS as usize + 1).pow(2);

pub(super) type Journal = BTreeMap<ChunkPos, BTreeMap<Block, Cell>>;
pub(super) struct Window {
    center: Option<ChunkPos>,
    deep: Option<i64>,
    jobs: Subscriptions,
    pub(super) journal: Journal,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            center: None,
            deep: None,
            jobs: Subscriptions::new(
                Budget {
                    queued: 8,
                    workers: 1,
                    entries: COUNT,
                    bytes: COUNT * VOLUME * 4,
                },
                COUNT,
            ),
            journal: Default::default(),
        }
    }
}

impl Play {
    fn unload(&mut self, pos: ChunkPos) {
        // All changes are already in the session journal. Never acknowledge a disk save here.
        if self.world.phase(pos) == Phase::Dirty {
            self.world.begin_save(pos).unwrap().confirm();
        }
        self.light.unload(pos);
        self.world.unload(pos).unwrap();
        self.loaded.remove(&pos);
        self.landscape.changed(pos);
    }

    fn follow(&mut self, center: ChunkPos) {
        if self.window.center == Some(center) {
            return;
        }
        let scope = Scope {
            world: "local:save:session".to_string().try_into().unwrap(),
            instance: self.instance.clone(),
        };
        // Each job holds a compact 16x16 surface recipe, not a full stack of empty sections.
        let view = View {
            center,
            heading: [0; 2],
        }
        .window(
            scope,
            0,
            Radii {
                simulation: Some(RADIUS),
                detail: Some(RADIUS),
                horizon: None,
            },
            Default::default(),
        )
        .unwrap();
        for pos in self
            .loaded
            .difference(view.active())
            .copied()
            .collect::<Vec<_>>()
        {
            self.unload(pos);
        }
        self.window.jobs.update(0, Some(view)).unwrap();
        self.window.center = Some(center);
    }

    pub(super) fn columns(&self, pos: ChunkPos) -> Vec<i32> {
        let d = self.sampler();
        let mut data = Vec::with_capacity((SIDE * SIDE * 7) as usize);
        for x in pos.0 * SIDE..(pos.0 + 1) * SIDE {
            for z in pos.1 * SIDE..(pos.1 + 1) * SIDE {
                data.extend(self.column_data(d.as_ref(), x, z));
            }
        }
        data
    }
    pub(super) fn sections(&self, pos: ChunkPos, columns: &[i32]) -> BTreeMap<i64, SectionData> {
        self.sections_at(pos, columns, self.window.deep)
    }
    pub(super) fn deep_at(&self, feet: Block) -> Option<i64> {
        if !self.game.layers.caves || !self.is_terrain() {
            return None;
        }
        let [x, y, z] = feet.0;
        (y <= self.generator.column(x, z).height - 3).then_some(y)
    }
    pub(super) fn sections_at(
        &self,
        pos: ChunkPos,
        columns: &[i32],
        deep: Option<i64>,
    ) -> BTreeMap<i64, SectionData> {
        if !self.is_terrain() {
            return self.relief_sections(pos, columns);
        }
        let caves = self.game.layers.caves;
        let sampler = self.sampler();
        let mut sections = BTreeMap::<i64, SectionData>::new();
        // Intersect the open interval (floor, cover) over all columns.
        // Preserve partial sections, frozen cover and later edits exactly.
        let rows = columns.as_chunks::<7>().0;
        let (mut first, mut end) = (0, 0);
        if rows.len() == (SIDE * SIDE) as usize
            && i64::from(rows[0][1]) - i64::from(rows[0][0]) > SIDE
            && rows.iter().all(|c| c[0] != i32::MIN && c[5] == rows[0][5])
        {
            let bounds = self.bounds.heights();
            let floor = i64::from(rows.iter().map(|c| c[0]).max().unwrap());
            let cover = i64::from(rows.iter().map(|c| c[1]).min().unwrap());
            first = ((floor + 1).max(bounds.start) + SIDE - 1).div_euclid(SIDE);
            end = cover.min(bounds.end).div_euclid(SIDE);
            for sy in first..end {
                sections.insert(sy, SectionData::filled(self.voxel(rows[0][5] as usize)));
            }
        }
        // Solid crust extends to the dimension floor, including worlds with
        // caves disabled. Interior sections share one palette entry. Fine
        // geology is overlaid around exposed rock and the moving player.
        let bounds = self.bounds.heights();
        let layers = &self.game.layers;
        // Keep the entire interaction ray in the sampled interval even just
        // before the next vertical refresh, including large modded actors.
        let actor = &self.game.actor;
        let eye = (i64::from(actor.eye) + i64::from(UNIT) - 1) / i64::from(UNIT);
        let depth = layers
            .fill_depth
            .max(24)
            .max(actor.reach.ceil() as i64 + GEOLOGY_STEP as i64 + eye + 1);
        let mantle = sampler.as_ref().and_then(|d| d.definition().deep.as_ref());
        let rock = |y| {
            self.materials.initial[match mantle {
                Some((limit, id)) if y <= *limit => id,
                _ => &layers.base,
            }]
        };
        let common = rows
            .iter()
            .map(|col| i64::from(col[0]))
            .min()
            .unwrap_or(bounds.start)
            - depth;
        let mut top_of_rock = bounds.start;
        for sy in bounds.start.div_euclid(SIDE)..common.min(bounds.end).div_euclid(SIDE) {
            let lo = (sy * SIDE).max(bounds.start);
            let hi = sy * SIDE + (SIDE - 1);
            let layer = if lo == sy * SIDE && rock(lo) == rock(hi) {
                SectionData::filled(self.voxel(rock(lo)))
            } else {
                let mut layer = SectionData::default();
                for y in lo..=hi {
                    let value = Some(self.voxel(rock(y)));
                    for x in 0..SIDE {
                        for z in 0..SIDE {
                            layer.set(Block([x, y, z]).split().1, value);
                        }
                    }
                }
                layer
            };
            sections.insert(sy, layer);
            top_of_rock = hi + 1;
        }
        let mut set = |b: Block, value: Cell| {
            if !self.bounds.contains(b) {
                return;
            }
            let (Section([_, sy, _]), local) = b.split();
            sections.entry(sy).or_default().set(local, value);
        };
        for (i, col) in columns.as_chunks::<7>().0.iter().enumerate() {
            let x = pos.0 * SIDE + i as i64 / SIDE;
            let z = pos.1 * SIDE + i as i64 % SIDE;
            if col[0] == i32::MIN {
                continue;
            }
            let height = i64::from(col[0]);
            let bottom = top_of_rock;
            let beds = if col[0] == col[1] {
                sampler
                    .as_ref()
                    .and_then(|d| d.surface(x, z))
                    .and_then(|s| s.biome)
                    .and_then(|b| b.paint.as_ref())
            } else {
                None
            };
            let stratum = |y| beds.filter(|_| height - y <= 24).and_then(|p| p.stratum(y));
            let top = i64::from(col[1]) + 1;
            let (before, after) = if first < end {
                (first * SIDE, end * SIDE)
            } else {
                (top, top)
            };
            for y in (bottom..before.min(bounds.end)).chain(after.max(bottom)..top.min(bounds.end))
            {
                let index = match height - y {
                    ..0 if y == i64::from(col[1]) => col[6] as usize,
                    ..0 => col[5] as usize,
                    0 => col[2] as usize,
                    2 if col[4] >= 0 => col[4] as usize,
                    _ if let Some(id) = stratum(y) => self.materials.initial[id],
                    d if d <= self.game.layers.fill_depth => {
                        self.materials.initial[&self.game.layers.fill]
                    }
                    _ => rock(y),
                };
                set(Block([x, y, z]), Some(self.voxel(index)));
            }
            if caves && let Some(d) = &sampler {
                // Materialize the mouth and the same rock below it on both
                // sides of a cliff. Deep travel adds a sliding vertical band.
                let column = self.generator.column(x, z);
                let surface_bottom = (height - depth).max(bounds.start);
                let upper = (height - 3).min(bounds.end - 1);
                let mut carve = |bottom: i64, top: i64| {
                    if bottom > top {
                        return;
                    }
                    let mut lining = None;
                    for y in (bottom..=top).rev() {
                        let at = Block([x, y, z]);
                        if !self.bounds.contains(at) {
                            continue;
                        }
                        let cell = match self.generator.layer(column, at) {
                            None => {
                                lining = d
                                    .ground(at, column)
                                    .biome
                                    .and_then(|b| b.paint.as_ref())
                                    .map(|p| self.materials.initial[&p.top]);
                                None
                            }
                            Some(Material::Water) => {
                                lining = None;
                                Some(self.voxel(self.materials.liquid))
                            }
                            Some(_) => {
                                let id = lining.take().unwrap_or_else(|| {
                                    let layers = &self.game.layers;
                                    let block = if height - y <= layers.fill_depth {
                                        stratum(y).unwrap_or(&layers.fill)
                                    } else {
                                        d.substrate(column, at)
                                            .or_else(|| stratum(y))
                                            .unwrap_or(&layers.base)
                                    };
                                    self.materials.initial[block]
                                });
                                Some(self.voxel(id))
                            }
                        };
                        set(at, cell);
                    }
                };
                if let Some(mid) = deep
                    && mid + depth < surface_bottom - 1
                {
                    carve(mid - depth, mid + depth);
                    carve(surface_bottom, upper);
                } else {
                    carve(
                        deep.map_or(surface_bottom, |y| surface_bottom.min(y - depth)),
                        upper,
                    );
                }
            }
            if col[3] >= 0 {
                set(Block([x, height + 1, z]), Some(self.voxel(col[3] as usize)));
            } else if col[1] > col[0]
                && let Some(d) = &sampler
            {
                self.grow_marine(d, x, z, &mut set);
            }
        }
        for part in self.landmarks(pos) {
            let [x, y, z] = part.min;
            let [w, h, d] = part.size;
            for i in x..x + w {
                for j in y..y + h {
                    for k in z..z + d {
                        set(Block([i, j, k]), Some(self.voxel(part.material)));
                    }
                }
            }
        }
        for (at, cell) in self.fragments(pos) {
            set(at, cell);
        }
        if let Some(edits) = self.window.journal.get(&pos) {
            for (&b, &value) in edits {
                set(b, value);
            }
        }
        sections
    }
    fn materialize(&mut self, pos: ChunkPos, columns: &[i32]) {
        let sections = self.sections(pos, columns);
        let ticket = self.world.request(pos).unwrap();
        self.world.begin_generation(&ticket).unwrap();
        self.world.load_sections(&ticket, 0, sections).unwrap();
        for (y, _) in self.world.chunk(pos).unwrap().sections() {
            self.light
                .activate(&self.world, Section([pos.0, y, pos.1]))
                .unwrap();
        }
        self.loaded.insert(pos);
        self.landscape.changed(pos);
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Admit at most one generation job per animation frame.
    pub fn stream(&mut self) -> bool {
        if self.epoch == 0 {
            return false;
        }
        let feet = self.actor.body.origin().0;
        let deep = self.deep_at(feet);
        if match (self.window.deep, deep) {
            (Some(a), Some(b)) => a.abs_diff(b) > GEOLOGY_STEP,
            (a, b) => a != b,
        } {
            let journal = std::mem::take(&mut self.window.journal);
            self.clear_window();
            self.window.journal = journal;
            self.window.deep = deep;
        }
        self.follow(feet.into());
        let Some(ticket) = self.window.jobs.dispatch() else {
            return false;
        };
        let key = ticket.key().clone();
        let pos = key.pos;
        let data = self.columns(pos);
        if !self.window.jobs.finish(ticket, data.into_boxed_slice()) {
            return false;
        }
        let columns = self.window.jobs.get(0, &key).unwrap().to_owned();
        self.materialize(pos, &columns);
        true
    }

    pub fn pressure(&self) -> Vec<u32> {
        let s = self.window.jobs.stats();
        [
            s.ready,
            s.queued + self.window.jobs.deferred(),
            s.running,
            s.reserved_bytes,
            self.loaded.len(),
        ]
        .map(|v| v as u32)
        .to_vec()
    }
    pub fn close(&mut self) -> Vec<u32> {
        self.input.cancel();
        self.epoch = 0;
        self.clear_window()
    }
}
impl Play {
    pub(super) fn clear_window(&mut self) -> Vec<u32> {
        self.window.jobs.update(0, None).unwrap();
        for pos in self.loaded.clone() {
            self.unload(pos);
        }
        self.landscape = Default::default();
        self.window.center = None;
        self.window.journal.clear();
        self.pressure()
    }
}

#[test]
fn reversal_cancels_queued_work_and_releases_every_reservation() {
    let mut p = Play::new(42, true);
    let start = p.actor.body;
    let Block([x, y, z]) = start.origin().0;
    for offset in [16, 64, 128, -128, 0] {
        p.actor.body = p.game.actor.body(Block([x + offset, y + 64, z])).unwrap();
        assert!(p.stream());
        assert!(p.pressure()[3] <= COUNT as u32 * VOLUME as u32 * 4);
    }
    while p.stream() {}
    assert_eq!(p.pressure(), [25, 0, 0, 409600, 25]);
    assert_eq!(p.close(), [0; 5]);
}
