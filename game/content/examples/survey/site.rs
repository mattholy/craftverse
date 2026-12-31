//! Survey only. Return a proposed layout without changing any live blocks.
use serde_json::json;
use std::collections::{BTreeSet, VecDeque};

const W: usize = 256;
const LEN: usize = W * W;
fn neighbors(i: usize, n: usize) -> impl Iterator<Item = usize> {
    [i.wrapping_sub(n), i.wrapping_sub(1), i + 1, i + n]
        .into_iter()
        .filter(move |&j| j < n * n && (i % n).abs_diff(j % n) <= 1)
}
fn square(x: usize, z: usize, size: usize) -> impl Iterator<Item = usize> {
    (z..z + size).flat_map(move |row| (x..x + size).map(move |col| row * W + col))
}
fn plot(i: usize) -> usize {
    (i / W / 16) * 16 + (i % W / 16)
}
fn level(cells: &[Option<i64>], x: usize, z: usize, size: usize) -> Option<(i64, u64)> {
    let mut heights = square(x, z, size)
        .map(|i| cells[i])
        .collect::<Option<Vec<_>>>()?;
    heights.sort_unstable();
    if heights.last()? - heights.first()? > 3 {
        return None;
    }
    let h = heights[heights.len() / 2];
    Some((h, heights.into_iter().map(|v| v.abs_diff(h)).sum()))
}
pub struct Site {
    pub center: [i64; 2],
    pub connected: usize,
    failed: Vec<[usize; 2]>,
    public: Option<[usize; 2]>,
    houses: Vec<[usize; 2]>,
    roads: BTreeSet<usize>,
    earth: u64,
}
impl Site {
    pub fn passes(&self) -> bool {
        self.connected * 5 >= 4 * 256 && self.public.is_some() && self.houses.len() == 12
    }
    pub fn report(&self) -> serde_json::Value {
        json!({"center":self.center,"connected":self.connected,"failedPlots":self.failed,
        "public":self.public,"homes":self.houses,"roads":self.roads.len(),"earth":self.earth,"ok":self.passes()})
    }
}

pub fn survey(center: [i64; 2], mut sample: impl FnMut(i64, i64) -> Option<i64>) -> Site {
    let mut cells = (0..LEN)
        .map(|i| {
            sample(
                center[0] + (i % W) as i64 - 128,
                center[1] + (i / W) as i64 - 128,
            )
        })
        .collect::<Vec<_>>();
    let mut seen = [false; 256];
    let mut core = BTreeSet::new();
    for (i, unusable) in seen.iter_mut().enumerate() {
        let x = i % 16 * 16;
        let z = i / 16 * 16;
        *unusable = level(&cells, x, z, 16).is_none()
            || square(x, z, 16).any(|a| {
                neighbors(a, W)
                    .filter(|&b| plot(b) == i)
                    .any(|b| cells[a].unwrap().abs_diff(cells[b].unwrap()) > 1)
            });
    }
    for start in 0..256 {
        if seen[start] {
            continue;
        }
        let mut group = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        seen[start] = true;
        while let Some(i) = queue.pop_front() {
            group.insert(i);
            for j in neighbors(i, 16) {
                if seen[j] {
                    continue;
                }
                // Require a walkable crossing on the shared side.
                let (lo, hi) = (i.min(j), i.max(j));
                let at = lo / 16 * 16 * W + lo % 16 * 16;
                if (0..16).any(|k| {
                    let (a, d) = if hi - lo == 1 {
                        (at + k * W + 15, 1)
                    } else {
                        (at + 15 * W + k, W)
                    };
                    cells[a].unwrap().abs_diff(cells[a + d].unwrap()) <= 1
                }) {
                    seen[j] = true;
                    queue.push_back(j);
                }
            }
        }
        if group.len() > core.len() {
            core = group;
        }
    }
    let mut site = Site {
        center,
        connected: core.len(),
        failed: (0..256)
            .filter(|i| !core.contains(i))
            .map(|i| [i % 16, i / 16])
            .collect(),
        public: None,
        houses: vec![],
        roads: BTreeSet::new(),
        earth: 0,
    };
    if core.len() < 205 {
        return site;
    }
    let mut lots = vec![];
    for (i, c) in cells.iter_mut().enumerate() {
        if !core.contains(&plot(i)) {
            *c = None
        }
    }
    // Select the cheapest 64 m square. Reserve all prospective building
    // footprints before routing, so later houses cannot cut an earlier road.
    let Some((cost, x, z, h)) = (0..49)
        .filter_map(|i| {
            let (x, z) = (i % 7 * 32, i / 7 * 32);
            level(&cells, x, z, 64).map(|(h, c)| (c, x, z, h))
        })
        .min()
    else {
        return site;
    };
    site.public = Some([x, z]);
    site.earth = cost;
    for i in square(x, z, 64) {
        cells[i] = Some(h)
    }
    for i in 0..64 {
        let (a, b) = (i % 8 * 32 + 4, i / 8 * 32 + 4);
        if (x..x + 64).contains(&a) && (z..z + 64).contains(&b) {
            continue;
        }
        if let Some((y, c)) = level(&cells, a, b, 24) {
            lots.push((c, a, b, y));
            for j in square(a, b, 24) {
                cells[j] = None;
            }
        }
    }
    let mut parent = vec![usize::MAX; LEN];
    let mut queue = VecDeque::new();
    for i in square(x, z, 64) {
        parent[i] = i;
        queue.push_back(i)
    }
    while let Some(i) = queue.pop_front() {
        for j in neighbors(i, W) {
            if parent[j] == usize::MAX
                && cells[j].is_some_and(|h| h.abs_diff(cells[i].unwrap()) <= 1)
            {
                parent[j] = i;
                queue.push_back(j);
            }
        }
    }
    lots.sort_unstable();
    for (c, a, b, y) in lots {
        let entrance = square(a, b, 24)
            .flat_map(|i| neighbors(i, W))
            .find(|&i| parent[i] != usize::MAX && cells[i].unwrap().abs_diff(y) <= 1);
        if let Some(mut i) = entrance {
            while parent[i] != i {
                site.roads.insert(i);
                i = parent[i];
            }
            site.houses.push([a, b]);
            site.earth += c;
            if site.houses.len() == 12 {
                break;
            }
        }
    }
    site
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roads_land_and_separation() {
        let site = survey([0, 0], |x, _| Some(x.rem_euclid(2)));
        assert!(site.passes());
        assert_eq!(site.earth, (64 * 64 + 12 * 24 * 24) / 2);
        let mut used = site.roads.clone();
        let [x, z] = site.public.unwrap();
        assert!(square(x, z, 64).all(|i| used.insert(i)));
        for [x, z] in site.houses {
            assert!(square(x, z, 24).all(|i| used.insert(i)))
        }
        let river = survey([0, 0], |x, _| (x != 0).then_some(1));
        assert_eq!(river.connected, 128);
        assert!(!river.passes());
        assert!(!survey([0, 0], |x, _| Some(if x < 0 { 0 } else { 4 })).passes());
        assert!(!survey([0, 0], |x, z| Some((x + z).rem_euclid(6))).passes());
    }
}
