//! Derived surfaces use the final vertical pair, including across section boundaries.
use super::{Cell, Change, Chunk, RuntimeId, Voxel};
use crate::coords::{Block, Section};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
pub struct CoverStates {
    rules: BTreeMap<RuntimeId, ([RuntimeId; 2], BTreeSet<RuntimeId>)>,
    triggers: BTreeSet<RuntimeId>,
}

impl CoverStates {
    /// Both variants must share shape, opacity and light. Include all states
    /// of each cover so evaluating a column never depends on traversal order.
    pub fn bind(&mut self, variants: [RuntimeId; 2], covers: BTreeSet<RuntimeId>) {
        self.triggers.extend(&covers);
        self.triggers.insert(variants[1]);
        for id in variants {
            self.rules.insert(id, (variants, covers.clone()));
        }
    }

    fn resolve(&self, at: Block, get: impl Fn(Block) -> Cell) -> Option<Voxel> {
        let mut surface = get(at)?;
        let (variants, covers) = self.rules.get(&surface.id)?;
        let [x, y, z] = at.0;
        let active = y
            .checked_add(1)
            .and_then(|y| get(Block([x, y, z])))
            .is_some_and(|v| covers.contains(&v.id));
        let next = variants[usize::from(active)];
        if next == surface.id {
            return None;
        }
        surface.id = next;
        Some(surface)
    }

    pub(super) fn update(
        &self,
        changes: &mut BTreeMap<Block, Change>,
        get: impl Fn(Block) -> Cell,
    ) {
        if self.rules.is_empty() {
            return;
        }
        let mut affected = BTreeSet::new();
        for (&at, change) in changes.iter() {
            if change.after.is_some_and(|v| self.rules.contains_key(&v.id)) {
                affected.insert(at);
            }
            let [x, y, z] = at.0;
            if [change.before, change.after]
                .into_iter()
                .flatten()
                .any(|v| self.triggers.contains(&v.id))
                && let Some(below) = y.checked_sub(1)
            {
                affected.insert(Block([x, below, z]));
            }
        }
        for at in affected {
            if let Some(v) =
                self.resolve(at, |b| changes.get(&b).map_or_else(|| get(b), |c| c.after))
            {
                let before = get(at);
                if before == Some(v) {
                    changes.remove(&at);
                } else {
                    changes.insert(
                        at,
                        Change {
                            before,
                            after: Some(v),
                        },
                    );
                }
            }
        }
    }

    pub(super) fn restore(&self, pos: super::ChunkPos, chunk: &mut Chunk) {
        if self.rules.is_empty() {
            return;
        }
        let mut fixes = Vec::new();
        for (sy, data) in chunk.sections() {
            // Ordinary terrain needs no scan unless a cover or an active state occurs.
            if !data.contains_any(&self.triggers) {
                continue;
            }
            let section = Section([pos.0, sy, pos.1]);
            for (local, v) in data.cells() {
                if !self.triggers.contains(&v.id) {
                    continue;
                }
                let at = section.block(local).unwrap();
                let [x, y, z] = at.0;
                for b in [Some(at), y.checked_sub(1).map(|y| Block([x, y, z]))]
                    .into_iter()
                    .flatten()
                {
                    if let Some(next) = self.resolve(b, |p| chunk.get(p)) {
                        fixes.push((b, next));
                    }
                }
            }
        }
        for (b, v) in fixes {
            let (section, local) = b.split();
            chunk
                .sections
                .get_mut(&section.0[1])
                .unwrap()
                .set(local, Some(v));
        }
    }
}
