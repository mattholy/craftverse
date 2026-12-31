//! The same bounded cuboids supply collision and distant silhouettes.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Landmark {
    chunk: Option<[i32; 2]>,
    scatter: Option<[i32; 4]>,
    parts: Vec<([i64; 3], [i64; 3], StableId)>,
}
pub(super) struct BoxPart {
    pub min: [i64; 3],
    pub size: [i64; 3],
    pub material: usize,
}
impl Game {
    pub fn references(&self) -> impl Iterator<Item = &StableId> {
        let l = &self.layers;
        [&l.top, &l.base, &l.fill, &l.liquid]
            .into_iter()
            .chain(&self.gate)
            .chain(self.circuit.iter().flat_map(|c| c.ids()))
            .chain(self.fauna.iter().flatten().map(|k| &k.ground))
            .chain(self.crop.iter().flat_map(|f| [&f.plant, &f.soil, &f.water]))
            .chain(self.fire.iter().flat_map(|f| f.ids()))
            .chain(l.surfaces.iter().map(|(_, id)| id))
            .chain(
                self.landmarks
                    .iter()
                    .flat_map(|r| r.parts.iter().map(|(_, _, id)| id)),
            )
    }
    pub fn validate_materials(&self, initial: &BTreeMap<StableId, usize>) -> bool {
        let l = &self.layers;
        (1..=64).contains(&l.depth)
            && (0..=l.depth).contains(&l.fill_depth)
            && self.references().all(|id| initial.contains_key(id))
            && self.landmarks.len() <= 128
            && self.landmarks.iter().all(|r| {
                let selector = match (r.chunk, r.scatter) {
                    (Some(_), None) => true,
                    (None, Some([_, _, n, k])) => n > 0 && (0..=n).contains(&k),
                    _ => false,
                };
                selector
                    && r.parts.len() <= 64
                    && r.parts.iter().all(|([x, y, z], [w, h, d], _)| {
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
impl Play {
    pub(super) fn landmarks(&self, pos: ChunkPos) -> Vec<BoxPart> {
        if self.instance != self.start_id || pos == self.home || self.game.landmarks.is_empty() {
            return vec![];
        }
        let x = pos.0 * SIDE + 8;
        let z = pos.1 * SIDE + 8;
        let c = self.generator.column(x, z);
        let rule = self.game.landmarks.iter().find(|r| match r.chunk {
            Some([i, j]) => {
                pos.0 - self.home.0 == i64::from(i) && pos.1 - self.home.1 == i64::from(j)
            }
            None => {
                let [a, b, n, k] = r.scatter.unwrap().map(i64::from);
                c.water.is_none() && (pos.0 * a + pos.1 * b).rem_euclid(n) < k
            }
        });
        rule.into_iter()
            .flat_map(|r| &r.parts)
            .map(|([u, v, w], size, id)| BoxPart {
                min: [x + u, c.height + 1 + v, z + w],
                size: *size,
                material: self.materials.initial[id],
            })
            .collect()
    }
}
