//! Optional CPU experiment. Only fully covered bins of opaque top faces
//! contribute. Near-plane intersections, holes and uncertain edges stay visible.
use super::*;
const N: usize = 32;
type Grid = [[f32; N]; N];
#[derive(Default)]
pub(super) struct Depth(BTreeMap<Key, Vec<Patch>>);
impl Depth {
    pub(super) fn filter(&mut self, play: &Play, pose: Pose, frame: &mut Frame) {
        self.0.retain(|&k, _| play.keep(k));
        for (k, v) in &frame.upload {
            if matches!(k, Key::Near(_) | Key::Far(_)) {
                self.0.insert(
                    *k,
                    v.iter()
                        .copied()
                        .filter(|p| (p[3] as u32 & 7) == 2)
                        .collect(),
                );
            }
        }
        let (sy, cy) = pose.yaw.sin_cos();
        let (sp, cp) = pose.pitch.sin_cos();
        let project = |x: f32, y: f32, z: f32| {
            let [a, b, c] = pose.origin;
            let f = (x - a) * cy + (z - c) * sy;
            let d = f * cp + (y - b) * sp;
            let k = 1.428148 / d;
            [
                ((z - c) * cy - (x - a) * sy) * k / pose.aspect,
                ((y - b) * cp - f * sp) * k,
                d,
            ]
        };
        let mut bins: Grid = [[f32::INFINITY; N]; N];
        let scale = N as f32 * 0.5;
        let bin = |v: f32| ((v + 1.) * scale).clamp(0., N as f32 - 1.) as usize;
        let mut coarse = [[f32::INFINITY; N / 4]; N / 4];
        let mut ready = false;
        frame.draw.retain(|k| {
            if let Key::Near(_) = k {
                for p in &self.0[k] {
                    let [x, y, z, _, _, _, _, w, h] = *p;
                    let corners = [(x, z), (x + w, z), (x + w, z + h), (x, z + h)]
                        .map(|(a, b)| project(a, y + 1., b));
                    if corners.iter().any(|v| v[2] <= 0.1) {
                        continue;
                    }
                    let far = corners.iter().map(|v| v[2]).fold(0., f32::max);
                    let range = |i: usize| {
                        bin(corners.iter().map(|v| v[i]).fold(1., f32::min))
                            ..=bin(corners.iter().map(|v| v[i]).fold(-1., f32::max))
                    };
                    for i in range(0) {
                        for j in range(1) {
                            let inside = (0..4).all(|n| {
                                let a = corners[n];
                                let b = corners[(n + 1) % 4];
                                let dx = b[0] - a[0];
                                let dy = b[1] - a[1];
                                let x = (i as f32 + 0.5) / scale - 1. - a[0];
                                let y = (j as f32 + 0.5) / scale - 1. - a[1];
                                dy * x - dx * y > (dx.abs() + dy.abs()) * 0.51 / scale
                            });
                            if inside {
                                bins[i][j] = bins[i][j].min(far);
                            }
                        }
                    }
                }
            }
            let Key::Far(p) = k else { return true };
            if !ready {
                for (i, row) in coarse.iter_mut().enumerate() {
                    for (j, v) in row.iter_mut().enumerate() {
                        *v = bins[i * 4..i * 4 + 4]
                            .iter()
                            .flat_map(|r| r[j * 4..j * 4 + 4].iter().copied())
                            .fold(0., f32::max);
                    }
                }
                ready = true;
            }
            let tile = &play.landscape.far[p];
            let mut lo = [N; 2];
            let mut hi = [0; 2];
            let mut near = f32::INFINITY;
            for x in [p.0, p.0 + 1] {
                for z in [p.1, p.1 + 1] {
                    for y in [tile.min, tile.max] {
                        let v = project((x * SIDE) as f32, y, (z * SIDE) as f32);
                        if v[2] < 0.1 {
                            return true;
                        }
                        near = near.min(v[2]);
                        for i in 0..2 {
                            lo[i] = lo[i].min(bin(v[i]));
                            hi[i] = hi[i].max(bin(v[i]));
                        }
                    }
                }
            }
            for i in lo[0]..=hi[0] {
                for j in lo[1]..=hi[1] {
                    if coarse[i / 4][j / 4] >= near - 0.1 && bins[i][j] >= near - 0.1 {
                        return true;
                    }
                }
            }
            false
        });
    }
}
