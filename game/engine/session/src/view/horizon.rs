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
    fn proxy(&self, c: Cell) -> Vec<Patch> {
        if c.side == 1 {
            let p = ChunkPos(c.x, c.z);
            let step = if self.window.journal.contains_key(&p) {
                1
            } else {
                16
            };
            return self.distant(p, step).1;
        }
        let x = c.x * SIDE;
        let z = c.z * SIDE;
        let span = c.side * SIDE;
        let center = [x + span / 2, z + span / 2];
        let [u, v] = if self.instance == self.start_id && span >= 128 {
            self.generator.summit_in([x, z], span).unwrap_or(center)
        } else {
            center
        };
        let col = self.column_data(self.sampler().as_ref(), u, v);
        if col[0] == i32::MIN {
            return vec![];
        }
        let m = if col[1] > col[0] { col[6] } else { col[2] };
        let top = i64::from(col[1]) + 1;
        let skirt = (span * 2).clamp(128, 4096);
        let mut out = Vec::with_capacity(5);
        cuboid(
            &mut out,
            [x, top - skirt, z],
            [span, skirt, span],
            self.materials.entries[m as usize].render(),
            true,
        );
        out
    }
}

#[derive(Default)]
pub(super) struct Horizon {
    cache: BTreeMap<Cell, Vec<Patch>>,
    queue: Vec<Cell>,
    target: Option<ChunkPos>,
    resident: bool,
    radius: i64,
    bytes: usize,
}

impl Horizon {
    pub(super) fn keep(&self) -> bool {
        self.resident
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
    fn prepare(&mut self, play: &Play, center: ChunkPos, radius: i64) {
        self.target = Some(center);
        self.radius = radius;
        let cells = plan(center, radius, 4, &play.window.journal);
        let mut previous = std::mem::take(&mut self.cache);
        self.queue.clear();
        self.bytes = 0;
        for c in cells {
            if let Some(data) = previous.remove(&c) {
                self.bytes += data.len() * size_of::<Patch>();
                self.cache.insert(c, data);
            } else {
                self.queue.push(c);
            }
        }
    }
    pub(super) fn advance(
        &mut self,
        play: &Play,
        center: ChunkPos,
        bytes: usize,
        frame: &mut Frame,
    ) {
        let radius = play.distance;
        if radius == 0 {
            if self.radius > 0 {
                *self = Self::default()
            }
            return;
        }
        let moved = self.target != Some(center) || self.radius != radius;
        if moved {
            self.prepare(play, center, radius)
        }
        let building = moved || !self.queue.is_empty() || !self.resident;
        // All work is synchronous and bounded; a new plan discards unstarted jobs.
        if building {
            for _ in 0..72 {
                let Some(c) = self.queue.pop() else { break };
                let data = play.proxy(c);
                self.bytes += data.len() * size_of::<Patch>();
                self.cache.insert(c, data);
            }
            if self.queue.is_empty() {
                if self.bytes <= bytes {
                    let data: Vec<_> = self.cache.values().flatten().copied().collect();
                    self.resident = !data.is_empty();
                    if self.resident {
                        frame.upload.push((Key::Horizon, data));
                    }
                } else {
                    self.target = None;
                }
            }
        }
        if self.resident {
            frame.draw.push(Key::Horizon);
        }
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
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
    fn both_roots_preserve_disconnected_parts_and_open_spans() {
        use serde_json::{Value, json};
        let selection = ecology::tests::selection();
        for (mut p, id) in [
            (Play::new(42, true), "craftverse:rock"),
            (
                Play::open(42, true, false, &selection.to_string()).unwrap(),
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
            let mut mesh = p.proxy(cell);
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
                    false,
                );
            }
            assert_eq!(model.len(), 36);
            assert_eq!(mesh.split_off(mesh.len() - 36), model);
        }
    }
}
