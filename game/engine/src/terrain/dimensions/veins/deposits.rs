//! One deterministic cluster per shifted 8³ cell. The bulk path visits cells
//! once per chunk, then clips the sparse candidates to the original geology.
use super::*;
use crate::{
    coords::SIDE,
    random::WorldSeed,
    terrain::dimensions::{BiomeRule, CavernColumn},
    world::ChunkPos,
};
use std::ops::RangeInclusive;

const FACES: [[i64; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

#[derive(Clone, Copy)]
struct Candidate<'a> {
    vein: &'a Vein,
    y: i64,
    needs_boost: bool,
}

/// Candidates for a single horizontal chunk. Only the original substrate is
/// consulted, so a mined neighbour cannot change a cluster after reloading.
pub struct CavernDeposits<'d, 'a> {
    dimension: &'d Dimension<'a>,
    pos: ChunkPos,
    columns: Vec<Vec<Candidate<'a>>>,
}

fn grow_cluster(bits: u64, size: usize, origin: [i64; 2]) -> ([[i64; 3]; 16], usize) {
    let mut rng = WorldSeed(bits).terrain(1, origin);
    let mut cluster = [[0i64; 3]; 16];
    let mut count = 1;
    cluster[0] = [32, 40, 48].map(|n| ((bits >> n) & 7u64) as i64);
    // Branch from a random occupied voxel. Bound retries so
    // small clusters near cell edges may end slightly early.
    for _ in 1..size * 3 {
        if count == size {
            break;
        }
        let r = rng.next_u64();
        let mut q = cluster[(r as usize & 255) % count];
        let face = FACES[((r >> 8) % 6) as usize];
        for i in 0..3 {
            q[i] += face[i];
        }
        if q.iter().all(|p| (0..8).contains(p)) && !cluster[..count].contains(&q) {
            cluster[count] = q;
            count += 1;
        }
    }
    (cluster, count)
}

impl Vein {
    pub(super) fn valid_deposit(&self) -> bool {
        self.radius.is_none()
            && self.deep_block.is_none()
            && self.min_surface.is_none()
            && matches!(self.size, Some(1..=16))
            && self.hosts.as_ref().is_some_and(|hosts| {
                (1..=4).contains(&hosts.len())
                    && hosts.iter().enumerate().all(|(i, m)| {
                        matches!(
                            m,
                            Material::CavernRock
                                | Material::Ash
                                | Material::Basalt
                                | Material::Blackstone
                        ) && !hosts[..i].contains(m)
                    })
            })
    }

    // x and z are the origin of either a single point or an aligned chunk.
    // Use local offsets even for chunks touching the i64 coordinate limits.
    fn candidates(
        &self,
        g: Generator,
        [x, z]: [i64; 2],
        width: i64,
        heights: &RangeInclusive<i64>,
        mut emit: impl FnMut(i64, i64, i64, bool),
    ) {
        let lo = self.profile[0].0.max(*heights.start());
        let hi = self.profile.last().unwrap().0.min(*heights.end());
        if lo > hi {
            return;
        }
        let salt = u64::from(self.salt);
        let phase = salt.wrapping_mul(0x517cc1b727220a95);
        let origin = |p: i64, n: u32| -p.wrapping_add(((phase >> n) & 7) as i64).rem_euclid(8);
        let max_size = u64::from(self.size.expect("cavern vein"));
        for dy in (lo + origin(lo, 8)..=hi).step_by(8) {
            let chance = self
                .chance((dy + 4).clamp(self.profile[0].0, self.profile.last().unwrap().0))
                as u64;
            if chance == 0 {
                continue;
            }
            let domain = (0xac39000000000000 | salt) ^ (dy as u64).wrapping_mul(0x9e3779b97f4a7c15);
            for dx in (origin(x, 0)..width).step_by(8) {
                for dz in (origin(z, 16)..width).step_by(8) {
                    let bits = g.draw(domain, x.wrapping_add(dx), z.wrapping_add(dz));
                    let roll = bits % 1000;
                    let boost = roll >= chance;
                    if boost && (self.double_in.is_none() || roll >= 2 * chance) {
                        continue;
                    }
                    let size = 1 + ((bits >> 12) % max_size) as usize;
                    let (cluster, count) =
                        grow_cluster(bits, size, [x.wrapping_add(dx), z.wrapping_add(dz)]);
                    for &[u, v, w] in &cluster[..count] {
                        if (0..width).contains(&(dx + u))
                            && (0..width).contains(&(dz + w))
                            && (lo..=hi).contains(&(dy + v))
                        {
                            emit(dx + u, dy + v, dz + w, boost);
                        }
                    }
                }
            }
        }
    }

    fn passes_burial(
        &self,
        d: &Dimension<'_>,
        column: &CavernColumn,
        Block([x, y, z]): Block,
    ) -> bool {
        self.buried == 0
            || d.generator
                .draw(0x7130000000000000 ^ u64::from(self.salt) ^ y as u64, x, z)
                % 100
                >= u64::from(self.buried)
            || (column.material(y - 1).is_some()
                && column.material(y + 1).is_some()
                && [[1, 0], [-1, 0], [0, 1], [0, -1]]
                    .into_iter()
                    .all(|[dx, dz]| {
                        d.cavern_column(x.saturating_add(dx), z.saturating_add(dz))
                            .material(y)
                            .is_some()
                    }))
    }
}

impl<'a> Dimension<'a> {
    pub(in crate::terrain::dimensions) fn cavern_mineral(
        &self,
        at: Block,
        column: &CavernColumn,
        m: Material,
        biome: Option<&BiomeRule>,
    ) -> Option<&'a StableId> {
        let [x, y, z] = at.0;
        for vein in &self.kind.veins {
            if !vein.hosts.as_ref().is_some_and(|hosts| hosts.contains(&m)) {
                continue;
            }
            let mut found = false;
            vein.candidates(self.generator, [x, z], 1, &(y..=y), |_, _, _, boost| {
                found = !boost || biome.and_then(|b| b.cavern).map(|c| c.form) == vein.double_in;
            });
            if found && vein.passes_burial(self, column, at) {
                return Some(&vein.block);
            }
        }
        None
    }

    pub fn cavern_deposits(
        &self,
        pos: ChunkPos,
        heights: RangeInclusive<i64>,
    ) -> CavernDeposits<'_, 'a> {
        let mut columns = Vec::new();
        if self.kind.algorithm == Algorithm::Cavern && !self.kind.veins.is_empty() {
            columns.resize_with((SIDE * SIDE) as usize, Vec::new);
            let origin = [pos.0.wrapping_mul(SIDE), pos.1.wrapping_mul(SIDE)];
            for vein in &self.kind.veins {
                vein.candidates(
                    self.generator,
                    origin,
                    SIDE,
                    &heights,
                    |dx, y, dz, needs_boost| {
                        columns[(dx * SIDE + dz) as usize].push(Candidate {
                            vein,
                            y,
                            needs_boost,
                        });
                    },
                );
            }
        }
        CavernDeposits {
            dimension: self,
            pos,
            columns,
        }
    }
}

impl<'a> CavernDeposits<'_, 'a> {
    /// Ascending, unique replacements. A stable sort preserves the declared
    /// priority even when the first material is ineligible at this voxel.
    pub fn column(
        &mut self,
        x: i64,
        z: i64,
        col: &CavernColumn,
        mut emit: impl FnMut(i64, &'a StableId),
    ) {
        if self.columns.is_empty() || ChunkPos::from(Block([x, 0, z])) != self.pos {
            return;
        }
        let candidates =
            &mut self.columns[(x.rem_euclid(SIDE) * SIDE + z.rem_euclid(SIDE)) as usize];
        candidates.sort_by_key(|c| c.y);
        let mut last = None;
        for &Candidate {
            vein,
            y,
            needs_boost,
        } in candidates.iter()
        {
            if last == Some(y) {
                continue;
            }
            let Some(host) = col.material(y) else {
                continue;
            };
            if !vein.hosts.as_ref().unwrap().contains(&host) {
                continue;
            }
            let at = Block([x, y, z]);
            if needs_boost
                && self
                    .dimension
                    .select(at, col.environment(y))
                    .and_then(|b| b.cavern)
                    .map(|c| c.form)
                    != vein.double_in
            {
                continue;
            }
            if vein.passes_burial(self.dimension, col, at) {
                emit(y, &vein.block);
                last = Some(y);
            }
        }
    }
}
