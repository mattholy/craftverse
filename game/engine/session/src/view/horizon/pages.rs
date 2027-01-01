//! Group nearby tiles of equal resolution. A translation only replaces groups
//! whose membership or contents changed. Until the last upload, keep drawing
//! the previous complete partition, including its original culling bounds.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Group(i64, i64, i64);

impl Cell {
    fn group(self) -> Group {
        let span = self.side * 4;
        Group(self.x.div_euclid(span), self.z.div_euclid(span), span)
    }
}

struct Page {
    id: usize,
    min: [f32; 3],
    max: [f32; 3],
}

impl Page {
    fn new(id: usize, Group(x, z, span): Group, data: &[Patch]) -> Self {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for q in data {
            // Boxes store top Y, meshes store the lower corner and can span
            // a section. Include both skirt bottoms and vegetation/edits.
            lo = lo.min(if q[3] < 0. { q[1] + 1. - q[8] } else { q[1] });
            hi = hi.max(if q[3] < 0. {
                q[1] + 1.
            } else {
                q[1] + q[7].max(q[8]).max(1.)
            });
        }
        let w = span * SIDE;
        Self {
            id,
            min: [(x * w) as f32, lo, (z * w) as f32],
            max: [((x + 1) * w) as f32, hi, ((z + 1) * w) as f32],
        }
    }
}

#[derive(Default)]
pub(super) struct Pages {
    active: BTreeMap<Group, Vec<Page>>,
    staging: BTreeMap<Group, Vec<Page>>,
    retained: BTreeSet<usize>,
    next: usize,
    dirty: BTreeSet<Group>,
    work: Vec<(Group, Vec<Cell>)>,
    offset: usize,
}

impl Pages {
    fn discard(&mut self, group: Group) {
        for p in self.staging.remove(&group).into_iter().flatten() {
            self.retained.remove(&p.id);
        }
    }
    pub(super) fn changed(&mut self, cell: Cell) {
        let group = cell.group();
        self.discard(group);
        self.dirty.insert(group);
    }
    pub(super) fn cancel(&mut self) {
        // Drop just the unfinished group. Completed uploads are still valid
        // when every member survives a change of camera position.
        if let Some((group, _)) = self.work.last() {
            self.discard(*group);
        }
        self.work.clear();
        self.offset = 0;
        self.dirty.retain(|g| self.active.contains_key(g));
    }
    pub(super) fn reset_mesh(&mut self) {
        self.cancel();
        for p in std::mem::take(&mut self.staging).into_values().flatten() {
            self.retained.remove(&p.id);
        }
        self.dirty.extend(self.active.keys());
    }
    pub(super) fn keep(&self, id: usize) -> bool {
        self.retained.contains(&id)
    }
    pub(super) fn draw(&self, frustum: Option<&Frustum>, frame: &mut Frame) {
        for page in self.active.values().flatten() {
            if frustum.is_none_or(|f| f.intersects_aabb(page.min, page.max)) {
                frame.draw.push(Key::Horizon(page.id));
            }
        }
    }
    pub(super) fn upload(
        &mut self,
        cache: &BTreeMap<Cell, Vec<Patch>>,
        mut bytes: usize,
        frame: &mut Frame,
    ) -> bool {
        if self.work.is_empty() {
            let mut groups = BTreeMap::<Group, Vec<Cell>>::new();
            for &c in cache.keys() {
                let g = c.group();
                if !self.staging.contains_key(&g)
                    && (!self.active.contains_key(&g) || self.dirty.contains(&g))
                {
                    groups.entry(g).or_default().push(c);
                }
            }
            self.work.extend(groups);
        }
        while let Some((group, cells)) = self.work.last_mut() {
            let capacity = bytes.min(UPLOAD / 2) / size_of::<Patch>();
            if capacity == 0 {
                return false;
            }
            let mut page = Vec::new();
            while let Some(cell) = cells.last() {
                let src = &cache[cell][self.offset..];
                let count = src.len().min(capacity - page.len());
                page.extend_from_slice(&src[..count]);
                if count < src.len() {
                    self.offset += count;
                    break;
                }
                cells.pop();
                self.offset = 0;
            }
            if !page.is_empty() {
                let id = self.next;
                self.next += 1;
                self.staging
                    .entry(*group)
                    .or_default()
                    .push(Page::new(id, *group, &page));
                self.retained.insert(id);
                bytes -= page.len() * size_of::<Patch>();
                frame.upload.push((Key::Horizon(id), page));
            }
            if cells.is_empty() {
                self.work.pop();
            }
        }
        for group in std::mem::take(&mut self.dirty) {
            for page in self.active.remove(&group).into_iter().flatten() {
                self.retained.remove(&page.id);
            }
        }
        self.active.append(&mut self.staging);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_mid_upload_keeps_complete_groups_and_never_draws_a_partial_page() {
        let a = Cell {
            x: -20,
            z: 0,
            side: 1,
        };
        let b = Cell { x: 20, ..a };
        let patch = |c: Cell| [(c.x * SIDE) as f32, 64., 0., -1., 1., 1., 1., 1., 65.];
        let mut cache = BTreeMap::from([(a, vec![patch(a); 3]), (b, vec![patch(b); 2])]);
        let mut pages = Pages::default();
        let mut frame = Frame::default();
        let unit = size_of::<Patch>();
        assert!(pages.upload(&cache, UPLOAD, &mut frame));
        pages.draw(None, &mut frame);
        let old = frame.draw;
        assert_eq!(old.len(), 2);
        pages.reset_mesh();
        let mut partial = Frame::default();
        assert!(!pages.upload(&cache, 3 * unit, &mut partial));
        assert_eq!(partial.upload.len(), 2);
        pages.draw(None, &mut partial);
        assert_eq!(partial.draw, old);
        let completed = partial.upload[0].0;
        let aborted = partial.upload[1].0;
        pages.cancel();
        pages.changed(a);
        cache.get_mut(&a).unwrap().pop();
        let mut after = Frame::default();
        assert!(pages.upload(&cache, 2 * unit, &mut after));
        pages.draw(None, &mut after);
        assert_eq!(after.upload.len(), 1);
        assert!(after.draw.contains(&completed));
        assert!(!after.draw.contains(&aborted));
        assert_eq!(pages.retained.len(), 2);
        assert!(after.draw.iter().all(|k| !old.contains(k)));

        let pose = Pose {
            origin: [0., 64., 0.],
            yaw: 0.,
            pitch: 0.,
            fov_y: 70f32.to_radians(),
            aspect: 16. / 9.,
            near: 0.04,
            far: f32::INFINITY,
        };
        let mut visible = Frame::default();
        pages.draw(Some(&Frustum::from_pose(pose)), &mut visible);
        assert_eq!(visible.draw, [completed]);
        let mut turn = Frame::default();
        pages.draw(
            Some(&Frustum::from_pose(Pose {
                yaw: std::f32::consts::PI,
                ..pose
            })),
            &mut turn,
        );
        assert_eq!(turn.draw, [after.upload[0].0]);
        pages.changed(b);
        cache.remove(&b);
        let mut removal = Frame::default();
        assert!(pages.upload(&cache, 0, &mut removal));
        pages.draw(None, &mut removal);
        assert_eq!(removal.draw, turn.draw);
        assert!(removal.upload.is_empty());
    }
}
