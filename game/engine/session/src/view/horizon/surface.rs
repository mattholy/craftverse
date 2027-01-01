//! Sample every footprint before merging. A wall only needs to reach the
//! lowest adjoining cap, except where the neighbouring surface is unknown.
use super::*;

const GRID: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Cap {
    bottom: Option<i64>,
    top: i64,
    material: u64,
}
type Surface = [[Option<Cap>; GRID]; GRID];

fn mesh(caps: &Surface, n: usize, [x, z]: [i64; 2], step: i64, terrain: bool) -> Vec<Patch> {
    let mut out = Vec::new();
    let mut used = [[false; GRID]; GRID];
    let skirt = (step * 6).clamp(96, 4096);
    for i in 0..n {
        for j in 0..n {
            let Some(cap) = caps[i][j] else { continue };
            if used[i][j] {
                continue;
            }
            // Grow along Z, then take complete matching rows along X.
            let matches = |a: usize, b: usize| !used[a][b] && caps[a][b] == Some(cap);
            let mut end = j + 1;
            while end < n && matches(i, end) {
                end += 1;
            }
            let mut right = i + 1;
            while right < n && (j..end).all(|b| matches(right, b)) {
                right += 1;
            }
            for row in &mut used[i..right] {
                row[j..end].fill(true);
            }
            // All internal edges of the rectangle are level. Only its perimeter
            // can expose a side. Keep the full skirt at LOD seams and holes.
            let mut depth = if let Some(bottom) = cap.bottom {
                cap.top - bottom + 1
            } else if terrain {
                skirt.max(cap.top + 1)
            } else {
                skirt
            };
            if terrain && i > 0 && j > 0 && right < n && end < n {
                let mut ring = (i..right)
                    .flat_map(|a| [caps[a][j - 1], caps[a][end]])
                    .chain((j..end).flat_map(|b| [caps[i - 1][b], caps[right][b]]));
                if let Some(low) = ring.try_fold(cap.top - 1, |low, c| Some(low.min(c?.top))) {
                    depth = depth.min(cap.top - low);
                }
            }
            cuboid(
                &mut out,
                [
                    x + i as i64 * step,
                    cap.top - depth + 1,
                    z + j as i64 * step,
                ],
                [(right - i) as i64 * step, depth, (end - j) as i64 * step],
                cap.material,
            );
        }
    }
    out
}

impl Play {
    pub(super) fn proxy(&self, c: Cell, detail: i64) -> Vec<Patch> {
        if self.algorithm == Algorithm::Cavern {
            return self.cavern_proxy(c, detail);
        }
        if c.side == 1 {
            let p = ChunkPos(c.x, c.z);
            // The inner seam shares the near path. Edits retain exact geometry.
            let step = if self.window.journal.contains_key(&p) {
                1
            } else if detail == 4 {
                0
            } else {
                16
            };
            return self.distant(p, step).1;
        }
        let origin = [c.x * SIDE, c.z * SIDE];
        let divisions = match detail {
            4 if c.side == 2 || self.horizon_budget >= 8192 * 1024 => GRID,
            4 => 8,
            3 => 4,
            _ => 2,
        };
        let step = c.side * SIDE / divisions as i64;
        let terrain = self.is_terrain();
        let sampler = self.sampler();
        let mut caps: Surface = [[None; GRID]; GRID];
        let mut plants = Vec::new();
        for (i, row) in caps.iter_mut().take(divisions).enumerate() {
            for (j, cap) in row.iter_mut().take(divisions).enumerate() {
                let a = origin[0] + i as i64 * step;
                let b = origin[1] + j as i64 * step;
                let center = [a + step / 2, b + step / 2];
                // Match the coarse tree anchor in sample_landmarks.
                let [u, v] = if terrain {
                    self.generator.summit_in([a, b], step).unwrap_or(center)
                } else {
                    center
                };
                let (col, bottom) = self.column_profile(sampler.as_ref(), u, v);
                if col[0] == i32::MIN {
                    continue;
                }
                let top = i64::from(col[1]);
                let m = if col[1] > col[0] { col[6] } else { col[2] };
                *cap = Some(Cap {
                    bottom,
                    top,
                    material: self.materials.entries[m as usize].render(),
                });
                if detail == 4 && step <= 2 && col[3] >= 0 {
                    ground_cover(
                        &mut plants,
                        [u, top + 1, v],
                        &self.materials.entries[col[3] as usize],
                    );
                }
            }
        }
        let mut out = mesh(&caps, divisions, origin, step, terrain);
        out.append(&mut plants);

        let dense = detail == 4 && self.horizon_budget >= 32 * 1024 * 1024;
        if !terrain
            || self.game.landmarks.is_empty()
            || detail < 3
            || c.side > if dense { 16 } else { 8 }
        {
            return out;
        }
        let every = if dense {
            (c.side / 4).max(1)
        } else if c.side == 8 {
            8
        } else {
            (c.side / 2).max(1)
        } as u64;
        for i in 0..c.side {
            for j in 0..c.side {
                let pos = ChunkPos(c.x + i, c.z + j);
                if every > 1 && !self.generator.draw(947, pos.0, pos.1).is_multiple_of(every) {
                    continue;
                }
                for part in self.sample_landmarks(sampler.as_ref(), pos, c.side >= 4, step) {
                    cuboid(
                        &mut out,
                        part.min,
                        part.size,
                        self.materials.entries[part.material].render(),
                    );
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_terrace_covers_the_lowest_edge_in_every_direction() {
        let ground = Some(Cap {
            bottom: None,
            top: 2400,
            material: 1,
        });
        let ridge = Some(Cap {
            bottom: None,
            top: 2400,
            material: 2,
        });
        let mut caps = [[ground; GRID]; GRID];
        for row in &mut caps[1..3] {
            row[1..3].fill(ridge);
        }
        let depth = |grid: &Surface, terrain| {
            let patches = mesh(grid, 4, [-8, -8], 4, terrain);
            let p = patches.iter().find(|q| q[0] == -4. && q[2] == -4.).unwrap();
            assert_eq!(p[7], 8.);
            assert_eq!((-p[3] as i64 - 1) / 2048 + 1, 8);
            p[8]
        };
        assert_eq!(depth(&caps, true), 1.);
        assert_eq!(depth(&caps, false), 96.);
        for (i, j) in [(0, 2), (2, 0), (3, 2), (2, 3)] {
            caps[i][j] = Some(Cap {
                bottom: None,
                top: 100,
                material: 1,
            });
            assert_eq!(depth(&caps, true), 2300.);
            caps[i][j] = None;
            assert_eq!(depth(&caps, true), 2401.);
            caps[i][j] = ground;
        }
    }

    #[test]
    fn neighboring_islands_retain_distinct_undersides() {
        let mut caps = [[None; GRID]; GRID];
        for (i, base) in [-51, -43].into_iter().enumerate() {
            caps[0][i] = Some(Cap {
                top: -40,
                bottom: Some(base),
                material: 7,
            });
        }
        let p = mesh(&caps, 2, [0, 0], 4, false);
        assert_eq!(p.len(), 2);
        assert_eq!([p[0][8], p[1][8]], [12., 4.]);
    }

    #[test]
    fn full_cell_keeps_the_outer_skirt_and_long_run_encoding() {
        let caps = [[Some(Cap {
            bottom: None,
            top: 5000,
            material: 1365 << 24,
        }); GRID]; GRID];
        let patches = mesh(&caps, GRID, [-65536, -131072], 4096, true);
        assert_eq!(patches.len(), 1);
        let p = patches[0];
        assert_eq!(
            [p[0], p[1], p[2], p[7], p[8]],
            [-65536., 5000., -131072., 65536., 5001.]
        );
        let code = (-1. - p[3]) as i64;
        assert_eq!(code & 2047, 1365);
        assert_eq!(((code >> 11) - 4095) * 16, 65536);
    }
}
