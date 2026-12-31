use super::*;
use craftverse_engine::{
    streaming::{Budget, Radii, Subscriptions, View},
    terrain::dimensions::Scope,
    world::{Cell, Phase, VOLUME},
};

const RADIUS: u16 = 2;
const COUNT: usize = (2 * RADIUS as usize + 1).pow(2);

pub(super) type Journal = BTreeMap<ChunkPos, BTreeMap<Block, Cell>>;
pub(super) struct Window {
    center: Option<ChunkPos>,
    jobs: Subscriptions,
    pub(super) journal: Journal,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            center: None,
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
            world: "local:session".to_string().try_into().unwrap(),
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
        let mut data = Vec::with_capacity((SIDE * SIDE * 5) as usize);
        for x in pos.0 * SIDE..(pos.0 + 1) * SIDE {
            for z in pos.1 * SIDE..(pos.1 + 1) * SIDE {
                data.extend(self.column_data(d.as_ref(), x, z));
            }
        }
        data
    }
    pub(super) fn sections(&self, pos: ChunkPos, columns: &[i32]) -> BTreeMap<i64, SectionData> {
        let mut sections = BTreeMap::<i64, SectionData>::new();
        let mut set = |b: Block, value: Cell| {
            if !self.bounds.contains(b) {
                return;
            }
            let (Section([_, sy, _]), local) = b.split();
            sections.entry(sy).or_default().set(local, value);
        };
        for (i, col) in columns.as_chunks::<5>().0.iter().enumerate() {
            let x = pos.0 * SIDE + i as i64 / SIDE;
            let z = pos.1 * SIDE + i as i64 % SIDE;
            if col[0] == i32::MIN {
                continue;
            }
            let height = i64::from(col[0]);
            for y in height - self.game.layers.depth..=i64::from(col[1]) {
                let index = match height - y {
                    ..0 => self.materials.liquid,
                    0 => col[2] as usize,
                    2 if col[4] >= 0 => col[4] as usize,
                    d if d <= self.game.layers.fill_depth => {
                        self.materials.initial[&self.game.layers.fill]
                    }
                    _ => self.materials.initial[&self.game.layers.base],
                };
                set(Block([x, y, z]), Some(self.voxel(index)));
            }
            if col[3] >= 0 {
                set(Block([x, height + 1, z]), Some(self.voxel(col[3] as usize)));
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
        self.follow(self.actor.body.origin().0.into());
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
