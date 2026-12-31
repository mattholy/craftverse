//! Traverse adjoining surface cells. Timing is a conservative locomotion
//! estimate, not real-time, rendering, hunger or vegetation simulation.
use craftverse_engine::terrain::{Biome, Column, Generator};
use std::collections::BTreeMap;

pub fn major(c: Column) -> Option<Biome> {
    if c.water.is_some() || c.shore.is_some() || c.floodplain || c.island {
        return None;
    }
    match c.climate.biome {
        Biome::Meadow | Biome::Steppe | Biome::Forest => Some(c.climate.biome),
        _ => None,
    }
}
pub fn cost(from: Column, to: Column) -> Option<u32> {
    if to.water.is_some() {
        return None;
    }
    // 78 fixed units/tick on foot. Allow a full jump for each ascent.
    match to.height - from.height {
        -1 => Some(21),
        0 => Some(14),
        1 => Some(48),
        _ => None,
    }
}
pub fn walk(g: Generator, [x, z]: [i64; 2]) -> BTreeMap<String, (u32, [i64; 2])> {
    let mut found = BTreeMap::new();
    for axis in [false, true] {
        for sign in [-1, 1] {
            for bend in [0, -1, 1] {
                let mut prev = g.column(x, z);
                let mut ticks = 0;
                let mut last = None;
                let mut depth = 0;
                let (mut a, mut b) = (x, z);
                for i in 1..=2600 {
                    let delta = if bend != 0 && i % 3 == 0 {
                        (0, bend)
                    } else {
                        (sign, 0)
                    };
                    let (dx, dz) = if axis { (delta.1, delta.0) } else { delta };
                    a += dx;
                    b += dz;
                    let next = g.column(a, b);
                    let Some(dt) = cost(prev, next) else { break };
                    ticks += dt;
                    if ticks > 36000 {
                        break;
                    }
                    let zone = major(next);
                    if last != zone {
                        depth = 0;
                        last = zone
                    }
                    depth += 1;
                    // 86 cells on a bent route span at least 64 m.
                    if let Some(zone) = zone
                        && depth == if bend == 0 { 65 } else { 87 }
                    {
                        let entry = found.entry(format!("{zone:?}")).or_insert((ticks, [a, b]));
                        if ticks < entry.0 {
                            *entry = (ticks, [a, b])
                        }
                    }
                    prev = next;
                }
            }
        }
    }
    found
}
