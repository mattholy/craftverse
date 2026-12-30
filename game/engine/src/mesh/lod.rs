//! Multi-level LOD selection, hierarchy swaps and far-tile edit invalidation.

use std::{collections::BTreeMap, sync::Arc};

/// Discrete distance levels. Coarser levels sample the same lattice more sparsely.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// 16³ full section mesh.
    Voxel,
    /// Single horizon tile.
    Tile,
    /// 2×2 tile overview.
    Overview,
    /// 4×4 tile horizon silhouette.
    Horizon,
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Voxel, Self::Tile, Self::Overview, Self::Horizon];

    /// Horizontal footprint in blocks, independent of the sampling step.
    fn span(self) -> i64 {
        let section = crate::coords::SIDE;
        let tile = crate::streaming::TILE_CHUNKS * section;
        match self {
            Self::Voxel => section,
            Self::Tile => tile,
            Self::Overview => 2 * tile,
            Self::Horizon => 4 * tile,
        }
    }

    /// Smallest feature this level can faithfully keep, in blocks.
    pub fn step(self) -> f32 {
        match self {
            Self::Voxel => 1.0,
            Self::Tile => 16.0,
            Self::Overview => 64.0,
            Self::Horizon => 256.0,
        }
    }

    pub fn coarser(self) -> Option<Self> {
        match self {
            Self::Voxel => Some(Self::Tile),
            Self::Tile => Some(Self::Overview),
            Self::Overview => Some(Self::Horizon),
            Self::Horizon => None,
        }
    }

    pub fn finer(self) -> Option<Self> {
        match self {
            Self::Voxel => None,
            Self::Tile => Some(Self::Voxel),
            Self::Overview => Some(Self::Tile),
            Self::Horizon => Some(Self::Overview),
        }
    }
}

/// Screen-space size in pixels of a world length at `distance`.
pub fn screen_px(world: f32, distance: f32, viewport_h: f32, fov_y: f32) -> f32 {
    let d = distance.max(1.0e-3);
    (world / d) * (viewport_h / (2.0 * (fov_y * 0.5).tan()))
}

/// Coarsest level that can still represent `feature` and whose sampling
/// step stays within `max_error_px` on screen. Falls back to the finest
/// level that can represent the feature when every step is too large.
/// Silhouette-critical features (bridges, cave mouths) pass a small `feature`.
pub fn select_level(
    distance: f32,
    feature: f32,
    viewport_h: f32,
    fov_y: f32,
    max_error_px: f32,
    min_feature_px: f32,
) -> Level {
    let mut chosen = Level::Voxel;
    let mut representable = false;
    for level in Level::ALL {
        if level.step() > feature {
            break;
        }
        representable = true;
        let error = screen_px(level.step(), distance, viewport_h, fov_y);
        if error <= max_error_px {
            chosen = level;
        }
    }
    if !representable {
        return Level::Voxel;
    }
    // A feature already below `min_feature_px` is sub-pixel; the error budget
    // alone decides. Otherwise the representable bound above keeps it intact.
    let _ = min_feature_px;
    chosen
}

/// Hysteretic selection: only move when the neighbour is clearly better.
/// Prevents a stationary camera from flapping at a distance boundary.
pub fn select_stable(
    current: Option<Level>,
    distance: f32,
    feature: f32,
    viewport_h: f32,
    fov_y: f32,
    max_error_px: f32,
    min_feature_px: f32,
) -> Level {
    let target = select_level(
        distance,
        feature,
        viewport_h,
        fov_y,
        max_error_px,
        min_feature_px,
    );
    let Some(current) = current else {
        return target;
    };
    if current == target {
        return current;
    }
    if current < target {
        // Coarsen only when the coarser step still has margin under budget.
        let coarse_error = screen_px(target.step(), distance, viewport_h, fov_y);
        if coarse_error * 1.1 > max_error_px {
            return current;
        }
    } else {
        // Refine only when the current step is clearly over budget.
        let error = screen_px(current.step(), distance, viewport_h, fov_y);
        if error <= max_error_px * 1.1 {
            return current;
        }
    }
    target
}

/// Horizontal tile key at a level. `Level::Voxel` uses section coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TileKey {
    pub level: Level,
    pub x: i64,
    pub z: i64,
}

impl TileKey {
    /// Parent key that contains this tile.
    pub fn parent(self) -> TileKey {
        let Some(level) = self.level.coarser() else {
            return self;
        };
        let width = level.span() / self.level.span();
        Self {
            level,
            x: self.x.div_euclid(width),
            z: self.z.div_euclid(width),
        }
    }

    /// Enumerate the complete horizontal footprint without allocating a list.
    /// Voxel and keys outside the representable child lattice have no children.
    pub fn children(self) -> Option<impl ExactSizeIterator<Item = Self> + Clone> {
        let level = self.level.finer()?;
        let width = self.level.span() / level.span();
        let x = self.x.checked_mul(width)?;
        let z = self.z.checked_mul(width)?;
        Some((0..(width * width) as usize).map(move |i| Self {
            level,
            x: x + i as i64 % width,
            z: z + i as i64 / width,
        }))
    }

    /// Keep drawing the resident parent until every finer mesh is drawable.
    pub fn replacement(
        self,
        ready: impl FnMut(Self) -> bool,
    ) -> Option<impl ExactSizeIterator<Item = Self>> {
        let children = self.children()?;
        children.clone().all(ready).then_some(children)
    }
}

/// One far-tile silhouette sample: signed height plus flags.
pub type Sample = i32;

/// Capture before reading the input snapshot. A replacement or eviction
/// invalidates the handle even if the same source version is requested again.
#[derive(Debug)]
pub struct FarJob {
    key: TileKey,
    id: Arc<()>,
}

#[derive(Default, Debug)]
struct FarEntry {
    latest: u64,
    pending: Option<Arc<()>>,
    visible: Option<(u64, Vec<Sample>)>,
}

/// One cache per world instance. Invalidated keys keep a version floor
/// until they leave the host's view.
#[derive(Default, Debug)]
pub struct FarCache {
    entries: BTreeMap<TileKey, FarEntry>,
}

impl FarCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(&mut self, key: TileKey, version: u64) -> Option<FarJob> {
        if let Some(entry) = self.entries.get(&key) {
            let invalidated = entry.visible.is_none() && entry.pending.is_none();
            if version < entry.latest || (invalidated && version == entry.latest) {
                return None;
            }
        }
        let entry = self.entries.entry(key).or_default();
        let id = Arc::new(());
        entry.latest = version;
        entry.pending = Some(id.clone());
        Some(FarJob { key, id })
    }

    pub fn finish(&mut self, job: FarJob, data: Vec<Sample>) -> bool {
        let Some(entry) = self.entries.get_mut(&job.key) else {
            return false;
        };
        if !entry
            .pending
            .as_ref()
            .is_some_and(|id| Arc::ptr_eq(id, &job.id))
        {
            return false;
        }
        entry.pending = None;
        entry.visible = Some((entry.latest, data));
        true
    }

    /// Synchronous writes only. Workers must carry a job across the build.
    pub fn publish(&mut self, key: TileKey, version: u64, data: Vec<Sample>) -> bool {
        self.begin(key, version)
            .is_some_and(|job| self.finish(job, data))
    }

    pub fn get(&self, key: TileKey) -> Option<(u64, &[Sample])> {
        self.entries
            .get(&key)?
            .visible
            .as_ref()
            .map(|(v, d)| (*v, d.as_slice()))
    }

    /// Invalidate both stored and in-flight silhouettes. A new snapshot
    /// must advance past the highest version issued before this edit.
    pub fn note_edit(&mut self, x: i64, z: i64) -> Vec<TileKey> {
        let mut dropped = Vec::new();
        for level in Level::ALL {
            let span = level.span();
            let key = TileKey {
                level,
                x: x.div_euclid(span),
                z: z.div_euclid(span),
            };
            if let Some(entry) = self.entries.get_mut(&key)
                && (entry.visible.is_some() || entry.pending.is_some())
            {
                entry.visible = None;
                entry.pending = None;
                dropped.push(key);
            }
        }
        dropped
    }

    /// Release samples, jobs and version floors outside the current view.
    pub fn retain(&mut self, mut keep: impl FnMut(TileKey) -> bool) {
        self.entries.retain(|key, _| keep(*key));
    }

    /// Height after applying a local edit to a stored column sample.
    pub fn edit_height(samples: &[Sample], column: usize, delta: i32) -> Vec<Sample> {
        let mut out = samples.to_vec();
        if let Some(slot) = out.get_mut(column) {
            *slot = slot.saturating_add(delta);
        }
        out
    }
}
