//! Sample the horizontal footprint at the selected stride, never the vertical
//! axis. A cavern can have several independent floors and ceilings at one X/Z.
use super::*;
use craftverse_engine::terrain::dimensions::Dimension;

impl Play {
    pub(super) fn cavern_proxy(&self, c: Cell, detail: i64) -> Vec<Patch> {
        let pos = ChunkPos(c.x, c.z);
        if c.side == 1 && self.window.journal.contains_key(&pos) {
            return self.distant(pos, 1).1;
        }
        let divisions = match detail {
            4 if c.side <= 2 && self.horizon_budget >= 16384 * 1024 => 8,
            4 => 4,
            3 => 2,
            _ => 1,
        };
        let width = c.side * SIDE;
        let d = self.sampler().expect("playable cavern");
        self.cavern_mesh(&d, [c.x * SIDE, c.z * SIDE], width, width / divisions)
    }

    // If there is no distant bank (disabled, cold start or too little memory),
    // close the four cut planes just outside the near window. No new terrain
    // is sampled and these faces never belong to editable or simulated chunks.
    pub(in crate::view) fn close_cavern_edges(&self, center: ChunkPos, out: &mut Vec<Patch>) {
        let d = self.sampler().expect("playable cavern");
        let [min, end] = d.definition().bounds;
        let rock = self.materials.entries[self.relief_material(&d, Material::CavernRock)].render();
        let x = (center.0 - RANGE) * SIDE;
        let z = (center.1 - RANGE) * SIDE;
        let width = (RANGE * 2 + 1) * SIDE;
        let span = [width as u32, (end - min) as u32];
        for (at, face, extent) in [
            ([x - 1, min, z], Face::PosX, [span[1], span[0]]),
            ([x + width, min, z], Face::NegX, [span[1], span[0]]),
            ([x, min, z - 1], Face::PosZ, span),
            ([x, min, z + width], Face::NegZ, span),
        ] {
            out.push(patch(at, face, extent, rock));
        }
    }

    pub(in crate::view) fn cavern_mesh(
        &self,
        d: &Dimension<'_>,
        [x, z]: [i64; 2],
        width: i64,
        step: i64,
    ) -> Vec<Patch> {
        let mut out = Vec::new();
        // Resolve the active package's block mapping once per material, not
        // once per layer of every column. Neighbouring strata can map to the
        // same block. Merge only if they actually touch.
        let mut palette = Vec::new();
        let mut render = |m| {
            if let Some(&(_, value)) = palette.iter().find(|&&(kind, _)| kind == m) {
                return value;
            }
            let value = self.materials.entries[self.relief_material(d, m)].render();
            palette.push((m, value));
            value
        };
        for a in (x..x + width).step_by(step as usize) {
            for b in (z..z + width).step_by(step as usize) {
                let column = d.cavern_column(a + step / 2, b + step / 2);
                let mut runs = column.spans().peekable();
                while let Some((lo, mut hi, m)) = runs.next() {
                    let value = render(m);
                    while let Some((_, end, _)) =
                        runs.next_if(|&(next, _, kind)| next == hi + 1 && render(kind) == value)
                    {
                        hi = end;
                    }
                    cuboid(&mut out, [a, lo, b], [step, hi - lo + 1, step], value);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nether() -> Play {
        let mut p = Play::new(2027, true);
        assert!(p.atmosphere()[3] >= 0.);
        assert_eq!(
            p.command(p.epoch(), r#"{"travel":"craftverse:world:nether"}"#),
            "ok"
        );
        assert!(p.atmosphere()[3] < 0.);
        p
    }

    #[test]
    fn every_stride_preserves_air_gaps_lava_ceilings_and_both_seals() {
        let mut p = nether();
        let tiles = ["bedrock", "netherrack", "lava"].map(|s| format!("craftverse:block:{s}"));
        assert_eq!(p.bind_tiles(&tiles), 3);
        let d = p.sampler().unwrap();
        let [min, end] = d.definition().bounds;
        let mut gaps = 0;
        let mut lava = false;
        let mut check = |data: &[Patch], width: i64| {
            let step = data[0][7] as i64;
            let columns = data.chunk_by(|a, b| (a[0], a[2]) == (b[0], b[2]));
            let mut area = 0;
            for column in columns {
                let [x, _, z, ..] = column[0];
                let source = d.cavern_column(x as i64 + step / 2, z as i64 + step / 2);
                let mut expected = vec![None; (end - min) as usize];
                for (lo, hi, m) in source.spans() {
                    lava |= m == Material::Lava;
                    let value = p.materials.entries[p.relief_material(&d, m)].render();
                    expected[(lo - min) as usize..=(hi - min) as usize].fill(Some(value));
                }
                for q in column {
                    let top = q[1] as i64;
                    let bottom = top + 1 - q[8] as i64;
                    let value = expected[(bottom - min) as usize].unwrap();
                    let mut one = vec![];
                    cuboid(
                        &mut one,
                        [x as i64, bottom, z as i64],
                        [step, top - bottom + 1, step],
                        value,
                    );
                    assert_eq!(*q, one[0]);
                    for y in bottom..=top {
                        assert_eq!(expected[(y - min) as usize].take(), Some(value));
                    }
                }
                assert!(expected.iter().all(Option::is_none));
                gaps += column
                    .windows(2)
                    .filter(|w| w[0][1] < w[1][1] - w[1][8])
                    .count();
                area += step * step;
            }
            assert_eq!(area, width * width);
        };
        let pos = ChunkPos(41, -17);
        for step in [0, 2, 4, 8, 16] {
            let (tile, data) = p.distant(pos, step);
            assert_eq!([tile.min, tile.max], [min as f32, end as f32]);
            check(&data, SIDE);
        }
        for side in [1, 2, 8, 256, 4096] {
            for detail in 1..=4 {
                check(
                    &p.proxy(
                        Cell {
                            x: -side,
                            z: 0,
                            side,
                        },
                        detail,
                    ),
                    side * SIDE,
                );
            }
        }
        assert!(lava && gaps > 500);
    }

    #[test]
    fn an_edited_cavern_never_falls_back_to_sampled_rock() {
        let mut p = nether();
        let block = p.pick(0., -1.56).unwrap().block;
        assert!(p.edit(0., -1.56, false, 0));
        assert!(p.world.get(block).unwrap().is_none());
        let pos = ChunkPos::from(block);
        let cell = Cell {
            x: pos.0,
            z: pos.1,
            side: 1,
        };
        let data = p.proxy(cell, 3);
        assert!(data.iter().any(|q| q[3] >= 0.));
        assert_eq!(data, p.distant(pos, 1).1);
        assert!(data.len() * size_of::<Patch>() <= UPLOAD);
    }

    #[test]
    fn full_cavern_horizon_fits_the_cache_and_does_not_change_the_world() {
        let mut p = nether();
        let state = (p.player(), p.pressure());
        for (radius, kib) in [(128, 8192), (512, 32768), (4096, 32768)] {
            p.set_distance(radius);
            p.set_budget(kib);
            let mut h = Horizon::default();
            let mut preview = false;
            for _ in 0..500 {
                let mut frame = Frame::default();
                h.advance(&p, ChunkPos(41, -17), UPLOAD, &mut frame);
                let bytes = frame
                    .upload
                    .iter()
                    .map(|(_, v)| v.len() * size_of::<Patch>())
                    .sum::<usize>();
                assert!(bytes <= UPLOAD);
                if !h.pending {
                    break;
                }
                preview |= h.front != 0;
            }
            assert!(preview && !h.pending && h.uploaded <= p.horizon_budget);
            assert_eq!((h.front, h.detail), (i64::from(radius), 4));
            assert_eq!((p.player(), p.pressure()), state);
        }
    }
}
