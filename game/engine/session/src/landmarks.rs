//! The same bounded cuboids supply collision and distant silhouettes.
pub(super) mod cavern;
use super::*;
pub(super) use cavern::CavernFeature;
use craftverse_engine::terrain::dimensions::Dimension;
use serde::Deserialize;

type Part = ([i64; 3], [i64; 3], StableId);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cluster {
    salt: u32,
    scale: u16,
    attempts: u8,
    density: Option<u8>,
    ground: StableId,
    #[serde(default)]
    biomes: Vec<StableId>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Landmark {
    chunk: Option<[i32; 2]>,
    scatter: Option<[i32; 4]>,
    cluster: Option<Cluster>,
    parts: Vec<Part>,
    #[serde(default)]
    variants: Vec<Vec<Part>>,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct BoxPart {
    pub min: [i64; 3],
    pub size: [i64; 3],
    pub material: usize,
}
impl Game {
    pub fn valid_groves(&self, catalog: &Catalog) -> bool {
        self.valid_cavern_features(catalog)
            && self
                .landmarks
                .iter()
                .filter_map(|r| r.cluster.as_ref())
                .all(|c| {
                    c.biomes.len() <= 64
                        && c.biomes
                            .iter()
                            .all(|id| catalog.biome(id.as_str()).is_some())
                })
    }
    pub fn grove_biomes(&self) -> impl Iterator<Item = &StableId> {
        self.landmarks
            .iter()
            .filter_map(|r| r.cluster.as_ref())
            .flat_map(|c| &c.biomes)
            .chain(self.cavern_features.iter().map(|c| &c.biome))
    }
    pub fn block_references(&self) -> impl Iterator<Item = &StableId> {
        let l = &self.layers;
        [&l.top, &l.base, &l.fill, &l.liquid]
            .into_iter()
            .chain(&self.gate)
            .chain(self.cavern_features.iter().flat_map(CavernFeature::blocks))
            .chain(self.circuit.iter().flat_map(|c| c.ids()))
            .chain(self.fauna.iter().flatten().map(|k| &k.ground))
            .chain(self.crop.iter().flat_map(|f| [&f.plant, &f.soil, &f.water]))
            .chain(self.fire.iter().flat_map(|f| f.ids()))
            .chain(
                self.fluid
                    .iter()
                    .flat_map(|f| f.contact.iter())
                    .flat_map(|c| c.ids()),
            )
            .chain(l.surfaces.iter().map(|(_, id)| id))
            .chain(self.landmarks.iter().flat_map(|r| {
                r.shapes()
                    .flatten()
                    .map(|(_, _, id)| id)
                    .chain(r.cluster.iter().map(|c| &c.ground))
            }))
    }
    pub fn validate_materials(&self, initial: &BTreeMap<StableId, usize>) -> bool {
        let l = &self.layers;
        (0..=64).contains(&l.fill_depth)
            && self.block_references().all(|id| initial.contains_key(id))
            && self.landmarks.len() <= 128
            && self.landmarks.iter().all(|r| {
                let selector = match (r.chunk, r.scatter, &r.cluster) {
                    (Some(_), None, None) => r.variants.is_empty(),
                    (None, Some([_, _, n, k]), None) => {
                        r.variants.is_empty() && n > 0 && (0..=n).contains(&k)
                    }
                    (None, None, Some(c)) => {
                        (16..=512).contains(&c.scale)
                            && (1..=8).contains(&c.attempts)
                            && c.density.is_none_or(|n| n <= 100)
                            && r.variants.len() <= 3
                            && r.shapes().all(|shape| {
                                !shape.is_empty() && shape.len() * usize::from(c.attempts) <= 64
                            })
                    }
                    _ => false,
                };
                selector
                    && r.parts.len() <= 64
                    && r.shapes().flatten().all(|([x, y, z], [w, h, d], _)| {
                        (-8..8).contains(x)
                            && (-8..8).contains(z)
                            && (-64..64).contains(y)
                            && (1..=8 - x).contains(w)
                            && (1..=8 - z).contains(d)
                            && (1..=64 - y).contains(h)
                    })
            })
    }
}
impl Landmark {
    fn shapes(&self) -> impl Iterator<Item = &Vec<Part>> {
        std::iter::once(&self.parts).chain(&self.variants)
    }
}

impl Play {
    // Fixed package landmarks are sparse and addressable. Preserve their
    // separate pieces (including open spans) even beyond the scatter rings.
    pub(super) fn fixed_landmarks(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.game.landmarks.iter().filter_map(|r| {
            let [x, z] = r.chunk?;
            (self.is_terrain() && self.instance == self.start_id).then_some(ChunkPos(
                self.home.0 + i64::from(x),
                self.home.1 + i64::from(z),
            ))
        })
    }

    fn stamp(&self, parts: &[Part], [x, y, z]: [i64; 3], out: &mut Vec<BoxPart>) {
        out.extend(parts.iter().map(|([u, v, w], size, id)| BoxPart {
            min: [x + u, y + v, z + w],
            size: *size,
            material: self.materials.part(id, *size),
        }));
    }

    pub(super) fn landmarks(&self, pos: ChunkPos) -> Vec<BoxPart> {
        self.sample_landmarks(self.sampler().as_ref(), pos, false, 1)
    }

    // A distant cell can evaluate dozens of source chunks. Resolve the
    // dimension's rule table once and share it with the surface pass.
    pub(super) fn sample_landmarks(
        &self,
        sampler: Option<&Dimension<'_>>,
        pos: ChunkPos,
        reduce: bool,
        step: i64,
    ) -> Vec<BoxPart> {
        let mut out = vec![];
        if !self.is_terrain()
            || self.instance != self.start_id
            || pos == self.home
            || self.game.landmarks.is_empty()
        {
            return out;
        }
        let x = pos.0 * SIDE + 8;
        let z = pos.1 * SIDE + 8;
        let habitat = sampler.and_then(|d| d.surface(x, z)).and_then(|s| s.biome);
        for r in &self.game.landmarks {
            if let Some(c) = &r.cluster {
                if !c.biomes.is_empty() && !habitat.is_some_and(|b| c.biomes.contains(&b.id)) {
                    continue;
                }
                // Cull incompatible groves once per chunk before trying
                // individual anchors. Each accepted anchor is checked again.
                let domain = 0xC100_0000_0000_0000 | u64::from(c.salt) << 8;
                let density = self.generator.patch_density(domain, x, z, c.scale)
                    * f64::from(c.density.unwrap_or(100))
                    / 100.;
                if density == 0. {
                    continue;
                }
                let mut occupied: Vec<[i64; 4]> = Vec::new();
                for i in 1..=c.attempts {
                    let random = self.generator.draw(domain + u64::from(i), pos.0, pos.1);
                    if (random as u16) as f64 >= density * 65536. {
                        continue;
                    }
                    let shape = r
                        .shapes()
                        .nth((random >> 48) as usize % (r.variants.len() + 1))
                        .unwrap();
                    let bounds = |axis: usize| {
                        let lo = shape.iter().map(|(p, _, _)| p[axis]).min().unwrap();
                        let hi = shape
                            .iter()
                            .map(|(p, s, _)| p[axis] + s[axis])
                            .max()
                            .unwrap();
                        (lo.min(0), hi.max(1))
                    };
                    let (a, b) = bounds(0);
                    let (d, e) = bounds(2);
                    let offset = |n: u16, low: i64, high: i64| {
                        i64::from(n) % (SIDE + 1 + low - high) - low - 8
                    };
                    let u = x + offset((random >> 16) as u16, a, b);
                    let v = z + offset((random >> 32) as u16, d, e);
                    if occupied.iter().any(|&[l, r, t, bottom]| {
                        u + a < r && u + b > l && v + d < bottom && v + e > t
                    }) {
                        continue;
                    }
                    if !c.biomes.is_empty()
                        && !sampler
                            .and_then(|d| d.surface(u, v))
                            .and_then(|s| s.biome)
                            .is_some_and(|b| c.biomes.contains(&b.id))
                    {
                        continue;
                    }
                    let col = self.column_data(sampler, u, v);
                    if col[1] != col[0] || col[2] as usize != self.materials.initial[&c.ground] {
                        continue;
                    }
                    occupied.push([u + a, u + b, v + d, v + e]);
                    // Keep the actual root and species, but pin the whole crown
                    // to the rendered cap, including when it crosses a steep slope.
                    let height = if step > 1 {
                        let a = u.div_euclid(step) * step;
                        let b = v.div_euclid(step) * step;
                        let [x, z] = self
                            .generator
                            .summit_in([a, b], step)
                            .unwrap_or([a + step / 2, b + step / 2]);
                        let sample = self.generator.column(x, z);
                        if sample.water.is_some() {
                            continue;
                        }
                        sample.height
                    } else {
                        i64::from(col[0])
                    };
                    let origin = [u, height + 1, v];
                    if reduce {
                        // Collapse a stack of same-material parts into one
                        // distant volume. Keep differently coloured supports.
                        let (_, _, id) = shape
                            .iter()
                            .max_by_key(|(_, size, _)| size.iter().product::<i64>())
                            .unwrap();
                        let mut lo = [i64::MAX; 3];
                        let mut hi = [i64::MIN; 3];
                        for part @ (p, size, m) in shape {
                            if m != id {
                                self.stamp(std::slice::from_ref(part), origin, &mut out);
                                continue;
                            }
                            for axis in 0..3 {
                                lo[axis] = lo[axis].min(p[axis]);
                                hi[axis] = hi[axis].max(p[axis] + size[axis]);
                            }
                        }
                        out.push(BoxPart {
                            min: std::array::from_fn(|i| origin[i] + lo[i]),
                            size: std::array::from_fn(|i| hi[i] - lo[i]),
                            material: self.materials.initial[id],
                        });
                    } else {
                        self.stamp(shape, origin, &mut out);
                    }
                }
                if !out.is_empty() {
                    break;
                }
                continue;
            }
            if let Some([i, j]) = r.chunk
                && (pos.0 - self.home.0 != i64::from(i) || pos.1 - self.home.1 != i64::from(j))
            {
                continue;
            }
            let col = self.generator.column(x, z);
            if let Some([a, b, n, k]) = r.scatter.map(|s| s.map(i64::from))
                && (col.water.is_some() || (pos.0 * a + pos.1 * b).rem_euclid(n) >= k)
            {
                continue;
            }
            self.stamp(&r.parts, [x, col.height + 1, z], &mut out);
            break;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn grassland_has_clearings_and_varied_trees() {
        let p = Play::new(42, true);
        let d = p.sampler().unwrap();
        let mut total = 0;
        let mut open = 0;
        let mut heights = BTreeSet::new();
        for x in 150..270 {
            for z in -722..-618 {
                let sample = d.surface(x * SIDE + 8, z * SIDE + 8).unwrap();
                if !sample
                    .biome
                    .is_some_and(|b| b.id.as_str() == "craftverse:biome:grassland")
                {
                    continue;
                }
                total += 1;
                let parts = p.landmarks(ChunkPos(x, z));
                if parts.is_empty() {
                    open += 1;
                }
                for part in parts {
                    if part.size[0] == 1 && part.size[2] == 1 {
                        heights.insert(part.size[1]);
                    }
                }
            }
        }
        eprintln!("grassland chunks={total} clear={open} trunk heights={heights:?}");
        assert!(total > 100 && open * 4 > total * 3 && open < total && heights.len() >= 3);
    }

    #[test]
    fn clusters_repeat_without_chunk_center_rows_and_reach_real_voxels() {
        let mut selection = ecology::tests::selection();
        selection["roots"] = json!({"shoal":"*"});
        selection["packages"].as_array_mut().unwrap().truncate(1);
        for p in [
            Play::new(42, true),
            Play::open(42, true, &selection.to_string()).unwrap(),
        ] {
            let mut offsets = BTreeSet::new();
            assert!(p.landmarks(p.home).is_empty());
            let mut gaps = 0;
            let mut found = false;
            for x in -9..=9 {
                for z in 2..=9 {
                    let pos = ChunkPos(p.home.0 + x, p.home.1 + z);
                    let parts = p.landmarks(pos);
                    assert_eq!(parts, p.landmarks(pos));
                    if parts.is_empty() {
                        gaps += 1;
                        continue;
                    }
                    let [u, _, v] = parts[0].min;
                    offsets.insert((u.rem_euclid(SIDE), v.rem_euclid(SIDE)));
                    for part in &parts {
                        let end = std::array::from_fn(|i| part.min[i] + part.size[i] - 1);
                        assert_eq!(ChunkPos::from(Block(part.min)), pos);
                        assert_eq!(ChunkPos::from(Block(end)), pos);
                    }
                    if !found {
                        let part = parts.last().unwrap();
                        let (section, local) = Block(part.min).split();
                        let cells = p.sections(pos, &p.columns(pos));
                        let voxel = cells[&section.0[1]].get(local).unwrap();
                        assert_eq!(voxel.id.index() as usize, part.material);
                        found = true;
                    }
                }
            }
            assert!(found && gaps > 0 && offsets.len() > 12);
        }
    }

    #[test]
    fn reject_mixed_selectors_bad_ground_and_unbounded_work() {
        let mut s = ecology::tests::selection();
        let mut root: Value =
            serde_json::from_str(s["packages"][0]["game"].as_str().unwrap()).unwrap();
        let valid = root["landmarks"][0].clone();
        for (key, value) in [
            ("chunk", json!([1, 2])),
            ("variants", json!([[]])),
            (
                "cluster",
                json!({"scale":0,"salt":1,"attempts":1,"ground":"shoal:block:crust"}),
            ),
            (
                "cluster",
                json!({"scale":32,"salt":1,"attempts":9,"ground":"shoal:block:crust"}),
            ),
            (
                "cluster",
                json!({"scale":32,"salt":1,"attempts":1,"ground":"shoal:block:absent"}),
            ),
        ] {
            root["landmarks"][0] = valid.clone();
            root["landmarks"][0][key] = value;
            s["packages"][0]["game"] = json!(root.to_string());
            assert!(Play::open(42, true, &s.to_string()).is_none());
        }
    }
}
