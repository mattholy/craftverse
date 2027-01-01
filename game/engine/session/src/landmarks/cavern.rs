//! Sample gaps between terrain runs, including galleries above the lava sea.
//! Each footprint also visits the neighbouring anchors whose crowns reach it.
use super::*;
use craftverse_engine::terrain::dimensions::{CavernColumn, Habitat, Sample};
use std::num::NonZeroU16;

type Vine = [StableId; 2];
type Scatter = (StableId, NonZeroU16);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Canopy {
    stem: StableId,
    cap: StableId,
    light: StableId,
    density: u8,
    #[serde(default = "default_height")]
    height: [u8; 3],
    #[serde(default = "default_thick")]
    thick: u8,
    hanging: Option<Vine>,
}

fn default_height() -> [u8; 3] {
    [6, 14, 27]
}

fn default_thick() -> u8 {
    10
}

impl Canopy {
    fn height(&self, bits: u64, gap: i64) -> i64 {
        let [lo, mid, max] = self.height;
        let (a, b) = if mid < max && (bits >> 8).is_multiple_of(9) {
            (mid + 1, max)
        } else {
            (lo, mid)
        };
        (i64::from(a) + ((bits >> 16) % u64::from(b - a + 1)) as i64).min(gap - 1)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CavernFeature {
    pub(super) biome: StableId,
    ground: Vec<StableId>,
    canopy: Option<Canopy>,
    climbing: Option<Vine>,
    #[serde(default)]
    cover: Vec<Scatter>,
    ceiling: Option<Scatter>,
}

impl CavernFeature {
    pub(super) fn blocks(&self) -> impl Iterator<Item = &StableId> {
        self.ground
            .iter()
            .chain(self.cover.iter().map(|c| &c.0))
            .chain(self.ceiling.iter().map(|c| &c.0))
            .chain(self.climbing.iter().flatten())
            .chain(self.canopy.iter().flat_map(|c| {
                [&c.stem, &c.cap, &c.light]
                    .into_iter()
                    .chain(c.hanging.iter().flatten())
            }))
    }
}

impl Game {
    pub(super) fn valid_cavern_features(&self, catalog: &Catalog) -> bool {
        let mut seen = BTreeSet::new();
        self.cavern_features.len() <= 64
            && self.cavern_features.iter().all(|f| {
                seen.insert(&f.biome)
                    && catalog
                        .biome(f.biome.as_str())
                        .is_some_and(|b| matches!(b.habitat, Habitat::Cavern | Habitat::Any))
                    && (1..=8).contains(&f.ground.len())
                    && f.cover.len() <= 8
                    && f.canopy.as_ref().is_none_or(|c| {
                        (1..=100).contains(&c.density)
                            && c.thick <= 100
                            && c.height.is_sorted()
                            && c.height[0] >= 6
                            && c.height[2] <= 32
                    })
            })
    }
}

// Keep the largest footprint and the neighbouring anchor search in sync.
const REACH: i64 = 3;
const PITCH: i64 = 6;
const CLUSTER: i64 = 5;

pub(crate) struct Garden<'a, 'b> {
    host: &'a Play,
    d: &'a Dimension<'b>,
    pos: ChunkPos,
    cover: Vec<(Block, usize)>,
    climbing: Vec<([i64; 3], i64, &'a Vine)>,
    canopies: Vec<([i64; 3], i64, u64, &'a Canopy)>,
    crowns: Vec<(Block, usize)>,
}

impl<'a, 'b> Garden<'a, 'b> {
    pub(crate) fn new(host: &'a Play, d: &'a Dimension<'b>, pos: ChunkPos) -> Option<Self> {
        (host.algorithm == Algorithm::Cavern && !host.game.cavern_features.is_empty()).then(|| {
            Self {
                host,
                d,
                pos,
                cover: Vec::new(),
                climbing: Vec::new(),
                canopies: Vec::new(),
                crowns: Vec::new(),
            }
        })
    }

    // A jittered lattice prevents adjacent stems, even across negative coordinates.
    fn anchor(&self, x: i64, z: i64) -> bool {
        self.center(x.div_euclid(PITCH), z.div_euclid(PITCH)) == [x, z]
    }

    fn center(&self, i: i64, j: i64) -> [i64; 2] {
        let bits = self.host.generator.draw(1800, i, j);
        let offset = |n: u64| 1 + (n % (PITCH - 2) as u64) as i64;
        [i * PITCH + offset(bits), j * PITCH + offset(bits >> 32)]
    }

    // A shared draw for a subset of nearby candidates leaves occasional clearings
    // without changing the marginal chance or imposing a rectangular tree line.
    fn density_roll(&self, x: i64, z: i64, seed: u64) -> u64 {
        if (seed >> 24).is_multiple_of(2) {
            return seed % 100;
        }
        let u = (x + ((seed >> 28) % 9) as i64).div_euclid(21);
        let v = (z + ((seed >> 36) % 9) as i64).div_euclid(21);
        self.host.generator.draw(1803, u, v) % 100
    }

    pub(crate) fn finish(mut self, sections: &mut BTreeMap<i64, SectionData>) {
        for x in self.pos.0 * SIDE - REACH..(self.pos.0 + 1) * SIDE + REACH {
            for z in self.pos.1 * SIDE - REACH..(self.pos.1 + 1) * SIDE + REACH {
                if ChunkPos::from(Block([x, 0, z])) != self.pos && self.anchor(x, z) {
                    self.scatter(x, z, &self.d.cavern_column(x, z));
                }
            }
        }
        // Inspect the local terrain only after all 256 columns have been built.
        // Query an outside column at most once, even for overlapping stories.
        let (pos, d) = (self.pos, self.d);
        let mut halo = BTreeMap::new();
        let mut air = |x, y, z| {
            let b = Block([x, y, z]);
            if ChunkPos::from(b) == pos {
                let (s, l) = b.split();
                sections.get(&s.0[1]).and_then(|row| row.get(l)).is_none()
            } else {
                halo.entry((x, z))
                    .or_insert_with(|| d.cavern_column(x, z))
                    .material(y)
                    .is_none()
            }
        };
        self.canopies.sort_unstable_by_key(|c| c.0);
        for (base, gap, bits, c) in std::mem::take(&mut self.canopies) {
            self.canopy(base, gap, bits, c, &mut air);
        }
        for (b, id) in self.crowns.into_iter().chain(self.cover) {
            let (s, l) = b.split();
            let row = sections.entry(s.0[1]).or_default();
            if row.get(l).is_none() {
                row.set(l, Some(self.host.voxel(id)));
            }
        }
        // Stop on the first obstruction. A shoot that meets the underside of
        // a cap must finish in a tip and never reappear above it.
        for ([x, y, z], height, vine) in self.climbing {
            let length = (1..=height)
                .take_while(|i| {
                    let (s, l) = Block([x, y + i, z]).split();
                    sections.get(&s.0[1]).and_then(|row| row.get(l)).is_none()
                })
                .count() as i64;
            for i in 1..=length {
                let (s, l) = Block([x, y + i, z]).split();
                let id = self.host.materials.initial[&vine[usize::from(i == length)]];
                sections
                    .entry(s.0[1])
                    .or_default()
                    .set(l, Some(self.host.voxel(id)));
            }
        }
    }

    fn rule(&self, sample: &Sample<'_>) -> Option<&'a CavernFeature> {
        let biome = sample.biome?;
        self.host
            .game
            .cavern_features
            .iter()
            .find(|f| f.biome == biome.id)
    }

    fn rooted(&self, at: Block, col: &CavernColumn) -> Option<&'a CavernFeature> {
        let sample = self.d.cavern_at(at, col);
        let f = self.rule(&sample)?;
        let material = sample.material?;
        if matches!(
            material,
            Material::Lava | Material::Water | Material::Bedrock
        ) {
            return None;
        }
        let palette = &self.host.materials.initial;
        let ground = self
            .host
            .relief_block(self.d, &sample, at.0[1] == col.floor)?;
        f.ground.iter().any(|id| palette[id] == ground).then_some(f)
    }

    pub(crate) fn scatter(&mut self, x: i64, z: i64, col: &CavernColumn) {
        let anchor = self.anchor(x, z);
        let own = ChunkPos::from(Block([x, 0, z])) == self.pos;
        let g = &self.host.generator;
        let [sx, sy, sz] = self.host.spawn_point.0;
        let mut spans = col.spans().peekable();
        while let Some((_, floor, material)) = spans.next() {
            let Some(&(roof, _, rock)) = spans.peek() else {
                break;
            };
            let gap = roof - floor - 1;
            if gap <= 0
                || (x.abs_diff(sx) <= 5 && z.abs_diff(sz) <= 5 && floor < sy + 3 && roof > sy)
            {
                continue;
            }
            // Unlike surface scatter, hanging clusters can grow over lava.
            let mut room = gap;
            if anchor
                && gap > CLUSTER
                && rock != Material::Lava
                && let Some((id, n)) = self
                    .rule(&self.d.cavern_at(Block([x, roof, z]), col))
                    .and_then(|f| f.ceiling.as_ref())
                && g.draw(1820 ^ (roof as u64).rotate_left(32), x, z)
                    .is_multiple_of(u64::from(n.get()))
            {
                self.cluster([x, roof, z], id);
                room -= CLUSTER;
            }
            if matches!(
                material,
                Material::Lava | Material::Water | Material::Bedrock
            ) {
                continue;
            }
            let Some(f) = self.rooted(Block([x, floor, z]), col) else {
                continue;
            };
            let palette = &self.host.materials.initial;
            let seed = g.draw(1801 ^ (floor as u64).rotate_left(32), x, z);
            if anchor
                && let Some(c) = &f.canopy
                && room > i64::from(c.height[0])
                && self.density_roll(x, z, seed) < u64::from(c.density)
            {
                self.canopies.push(([x, floor, z], room, seed, c));
                continue;
            }
            if !own {
                continue;
            }
            if let Some(vine) = &f.climbing
                && seed.is_multiple_of(31)
            {
                let h = room.min(2 + ((seed >> 8) % 8) as i64);
                self.climbing.push(([x, floor, z], h, vine));
            } else {
                for (k, (id, n)) in f.cover.iter().enumerate() {
                    if g.draw((1810 + k as u64) ^ (floor as u64).rotate_left(32), x, z)
                        .is_multiple_of(u64::from(n.get()))
                    {
                        self.cover.push((Block([x, floor + 1, z]), palette[id]));
                        break;
                    }
                }
            }
        }
    }

    fn place(&mut self, at: [i64; 3], id: &StableId) {
        if ChunkPos::from(Block(at)) == self.pos {
            self.crowns
                .push((Block(at), self.host.materials.initial[id]));
        }
    }

    fn cluster(&mut self, [x, roof, z]: [i64; 3], id: &StableId) {
        for [dx, dz] in [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]] {
            let bits =
                self.host
                    .generator
                    .draw(1821 ^ (roof as u64).rotate_left(32), x + dx, z + dz);
            let h = if dx == 0 && dz == 0 {
                CLUSTER
            } else {
                1 + (bits % 4) as i64
            };
            for i in 1..=h {
                self.place([x + dx, roof - i, z + dz], id);
            }
        }
    }

    fn canopy(
        &mut self,
        [x, y, z]: [i64; 3],
        gap: i64,
        bits: u64,
        c: &Canopy,
        air: &mut impl FnMut(i64, i64, i64) -> bool,
    ) {
        let h = c.height(bits, gap);
        let top = y + h;
        if !(y + 1..=top).all(|j| air(x, j, z)) {
            return;
        }
        let thick = (bits >> 35) % 100 < u64::from(c.thick);
        let radius = match h {
            6..=9 if !thick && bits & 1 == 0 => 1,
            11.. if thick || h >= 16 || (bits >> 32).is_multiple_of(3) => REACH,
            _ => 2,
        };
        // Clip only the outer rim to the nearest potential anchor. The same
        // horizontal partition applies on both sides of any chunk seam, even
        // when the neighbour is a different height or has not been loaded.
        let (i, j) = (x.div_euclid(PITCH), z.div_euclid(PITCH));
        let mut neighbours = Vec::with_capacity(8);
        for a in i - 1..=i + 1 {
            for b in j - 1..=j + 1 {
                let [u, v] = self.center(a, b);
                if [u, v] != [x, z] && (u - x).abs().max((v - z).abs()) <= 2 * radius {
                    neighbours.push([u, v]);
                }
            }
        }
        // The four inner shoulders meet the stem. Gaps along
        // the skirt are safe only when every remaining lobe has a parent.
        let start = self.crowns.len();
        for j in 1..h {
            self.place([x, y + j, z], &c.stem);
        }
        self.place([x, top, z], &c.cap);
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let ring = dx.abs().max(dz.abs());
                let dist = dx.abs() + dz.abs();
                if ring == 0 || (ring > 1 && dist > ring + 1) {
                    continue;
                }
                let (u, v) = (x + dx, z + dz);
                let seed = self.host.generator.draw(1802 ^ bits, u, v);
                let edge = ring == radius;
                let core = dist == 1 || !edge;
                if !core && dist > ring && seed % 10 < 4 {
                    continue;
                }
                if ring > 1
                    && neighbours
                        .iter()
                        .any(|&[a, b]| (u - a).pow(2) + (v - b).pow(2) <= dx * dx + dz * dz)
                {
                    continue;
                }
                let shoulder = top - ring;
                let upper = shoulder + i64::from(ring > 1 || (seed >> 6) % 5 >= dist as u64);
                let drop = if edge {
                    // Only a few long lobes. Short, ragged edges leave clear
                    // space under the cap, including on the uphill side.
                    let depth = if (seed >> 18).is_multiple_of(4) {
                        (h / 2).min(7)
                    } else {
                        2
                    };
                    ((seed >> 10) % (depth + 1) as u64) as i64
                } else {
                    i64::from((seed >> 15).is_multiple_of(4))
                };
                let mut lower = shoulder;
                if !(shoulder - 3..=upper).all(|k| air(u, k, v)) {
                    if core {
                        self.crowns.truncate(start);
                        return;
                    }
                    continue;
                }
                while lower > (shoulder - drop).max(y + 5) && air(u, lower - 4, v) {
                    lower -= 1;
                }
                if thick && dist == 1 {
                    let col = self.d.cavern_column(u, v);
                    if self
                        .rooted(Block([u, y, v]), &col)
                        .and_then(|f| f.canopy.as_ref())
                        .is_some_and(|side| side.stem == c.stem)
                        && (y + 1..lower).all(|j| air(u, j, v))
                    {
                        for j in y + 1..lower {
                            self.place([u, j, v], &c.stem);
                        }
                    }
                }
                let light = (seed >> 21).is_multiple_of(if edge { 19 } else { 10 });
                for k in lower..=upper {
                    let lamp = light && k == lower.max(shoulder - 1);
                    self.place([u, k, v], if lamp { &c.light } else { &c.cap });
                }
                if edge
                    && let Some(vine) = &c.hanging
                    && (seed >> 29).is_multiple_of(6)
                {
                    let length = (1..=(1 + ((seed >> 37) % 9) as i64).min(lower - y - 1))
                        .take_while(|i| air(u, lower - i, v))
                        .count() as i64;
                    for i in 1..=length {
                        self.place([u, lower - i, v], &vine[usize::from(i == length)]);
                    }
                }
            }
        }
    }
}
