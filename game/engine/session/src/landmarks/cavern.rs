//! Sample gaps between terrain runs, including galleries above the lava sea.
//! Each footprint also visits the neighbouring anchors whose crowns reach it.
use super::*;
use craftverse_engine::terrain::dimensions::{CavernColumn, Habitat};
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
    hanging: Option<Vine>,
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
                    && f.canopy
                        .as_ref()
                        .is_none_or(|c| (1..=100).contains(&c.density))
            })
    }
}

// Keep the largest footprint and the neighbouring anchor search in sync.
const REACH: i64 = 3;

pub(crate) struct Garden<'a, 'b> {
    host: &'a Play,
    d: &'a Dimension<'b>,
    pos: ChunkPos,
    cover: Vec<(Block, usize)>,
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
                canopies: Vec::new(),
                crowns: Vec::new(),
            }
        })
    }

    // A jittered lattice prevents adjacent stems, even across negative coordinates.
    fn anchor(&self, x: i64, z: i64) -> bool {
        let bits = self
            .host
            .generator
            .draw(1800, x.div_euclid(5), z.div_euclid(5));
        x.rem_euclid(5) == 1 + (bits % 3) as i64 && z.rem_euclid(5) == 1 + ((bits >> 32) % 3) as i64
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
            let rule = |y| {
                let sample = self.d.cavern_at(Block([x, y, z]), col);
                let b = sample.biome?;
                self.host
                    .game
                    .cavern_features
                    .iter()
                    .find(|f| f.biome == b.id)
                    .map(|f| (f, sample))
            };
            // Unlike surface scatter, hanging clusters can grow over lava.
            if anchor
                && gap >= 6
                && rock != Material::Lava
                && let Some((id, n)) = rule(roof).and_then(|(f, _)| f.ceiling.as_ref())
                && g.draw(1820 ^ (roof as u64).rotate_left(32), x, z)
                    .is_multiple_of(u64::from(n.get()))
            {
                self.cluster([x, roof, z], id);
            }
            if matches!(
                material,
                Material::Lava | Material::Water | Material::Bedrock
            ) {
                continue;
            }
            let Some((f, sample)) = rule(floor) else {
                continue;
            };
            let ground = if floor == col.floor
                && let Some(paint) = sample.surface_paint()
            {
                self.host.materials.initial[&paint.top]
            } else {
                self.host.relief_material(self.d, material)
            };
            let palette = &self.host.materials.initial;
            if !f.ground.iter().any(|id| palette[id] == ground) {
                continue;
            }
            let seed = g.draw(1801 ^ (floor as u64).rotate_left(32), x, z);
            if anchor
                && gap >= 7
                && let Some(c) = &f.canopy
                && seed % 100 < u64::from(c.density)
            {
                self.canopies.push(([x, floor, z], gap, seed, c));
                continue;
            }
            if !own {
                continue;
            }
            if let Some(vine) = &f.climbing
                && seed.is_multiple_of(31)
            {
                let h = gap.min(2 + ((seed >> 8) % 8) as i64);
                for i in 1..=h {
                    self.cover.push((
                        Block([x, floor + i, z]),
                        palette[&vine[usize::from(i == h)]],
                    ));
                }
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
                5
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
        let tall = (bits >> 8).is_multiple_of(8);
        let h = (6 + ((bits >> 12) % 7) as i64 + if tall { 6 } else { 0 }).min(gap - 1);
        let r = if h >= 11 { REACH } else { 2 };
        let top = y + h;
        // Reject a buried or severed crown using the immutable terrain, including
        // the neighbouring chunk even when it has not been streamed in yet.
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs() + dz.abs() >= 2 * r {
                    continue;
                }
                if !(top - 4..=top).all(|y| air(x + dx, y, z + dz)) {
                    return;
                }
            }
        }
        for j in 1..h {
            self.place([x, y + j, z], &c.stem);
        }
        for dx in -r..=r {
            for dz in -r..=r {
                let dist = dx.abs() + dz.abs();
                if dist == 2 * r {
                    continue;
                }
                let u = x + dx;
                let v = z + dz;
                let seed = self.host.generator.draw(1802 ^ bits, u, v);
                let edge = dx.abs().max(dz.abs()) == r;
                // Erode the corners more than the central disc. Its lower layer
                // stays connected to the stem even on ragged caps.
                if edge && dist > r && (seed >> 5).is_multiple_of(4) {
                    continue;
                }
                let upper = top - i64::from(edge && (dist > r || seed & 1 == 0));
                let lower = if edge {
                    top - 2 - ((seed >> 8) % 3) as i64
                } else {
                    top - 1
                };
                for i in lower..=upper {
                    let lamp = i == lower && (seed >> 16).is_multiple_of(12);
                    self.place([u, i, v], if lamp { &c.light } else { &c.cap });
                }
                if edge
                    && let Some(vine) = &c.hanging
                    && (seed >> 24).is_multiple_of(5)
                {
                    let length = (1..=(1 + ((seed >> 32) % 6) as i64).min(lower - y - 1))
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
