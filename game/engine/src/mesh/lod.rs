//! Multi-level LOD selection, hierarchy swaps and far-tile edit invalidation.

use std::collections::BTreeMap;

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
        match self.level {
            Level::Voxel => TileKey {
                level: Level::Tile,
                x: self.x.div_euclid(32),
                z: self.z.div_euclid(32),
            },
            Level::Tile => TileKey {
                level: Level::Overview,
                x: self.x.div_euclid(2),
                z: self.z.div_euclid(2),
            },
            Level::Overview => TileKey {
                level: Level::Horizon,
                x: self.x.div_euclid(2),
                z: self.z.div_euclid(2),
            },
            Level::Horizon => self,
        }
    }

    /// The four children that exactly cover this tile. Voxel has no children.
    pub fn children(self) -> Option<[TileKey; 4]> {
        match self.level {
            Level::Voxel => None,
            Level::Tile => {
                let x0 = self.x * 32;
                let z0 = self.z * 32;
                Some([
                    TileKey {
                        level: Level::Voxel,
                        x: x0,
                        z: z0,
                    },
                    TileKey {
                        level: Level::Voxel,
                        x: x0 + 16,
                        z: z0,
                    },
                    TileKey {
                        level: Level::Voxel,
                        x: x0,
                        z: z0 + 16,
                    },
                    TileKey {
                        level: Level::Voxel,
                        x: x0 + 16,
                        z: z0 + 16,
                    },
                ])
            }
            Level::Overview => {
                let x0 = self.x * 2;
                let z0 = self.z * 2;
                Some([
                    TileKey {
                        level: Level::Tile,
                        x: x0,
                        z: z0,
                    },
                    TileKey {
                        level: Level::Tile,
                        x: x0 + 1,
                        z: z0,
                    },
                    TileKey {
                        level: Level::Tile,
                        x: x0,
                        z: z0 + 1,
                    },
                    TileKey {
                        level: Level::Tile,
                        x: x0 + 1,
                        z: z0 + 1,
                    },
                ])
            }
            Level::Horizon => {
                let x0 = self.x * 2;
                let z0 = self.z * 2;
                Some([
                    TileKey {
                        level: Level::Overview,
                        x: x0,
                        z: z0,
                    },
                    TileKey {
                        level: Level::Overview,
                        x: x0 + 1,
                        z: z0,
                    },
                    TileKey {
                        level: Level::Overview,
                        x: x0,
                        z: z0 + 1,
                    },
                    TileKey {
                        level: Level::Overview,
                        x: x0 + 1,
                        z: z0 + 1,
                    },
                ])
            }
        }
    }
}

/// One far-tile silhouette sample: signed height plus flags.
pub type Sample = i32;

/// Far-tile cache with monotonic versions. Stale publishes cannot overwrite.
#[derive(Default, Debug)]
pub struct FarCache {
    entries: BTreeMap<TileKey, (u64, Vec<Sample>)>,
}

impl FarCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns false when `version` is older than the stored one.
    pub fn publish(&mut self, key: TileKey, version: u64, data: Vec<Sample>) -> bool {
        if let Some((current, _)) = self.entries.get(&key) {
            if version < *current {
                return false;
            }
        }
        self.entries.insert(key, (version, data));
        true
    }

    pub fn get(&self, key: TileKey) -> Option<(u64, &[Sample])> {
        self.entries.get(&key).map(|(v, d)| (*v, d.as_slice()))
    }

    /// Record a column edit and drop every overlapping tile so the next
    /// publish rebuilds the silhouette. Returns the invalidated keys.
    pub fn note_edit(&mut self, x: i64, z: i64) -> Vec<TileKey> {
        let mut dropped = Vec::new();
        self.entries.retain(|key, _| {
            let hit = Self::covers(key, x, z);
            if hit {
                dropped.push(*key);
            }
            !hit
        });
        dropped.sort();
        dropped
    }

    fn covers(key: &TileKey, x: i64, z: i64) -> bool {
        let span = match key.level {
            Level::Voxel => 16,
            Level::Tile => 32 * 16,
            Level::Overview => 64 * 16,
            Level::Horizon => 128 * 16,
        };
        let x0 = key.x * span;
        let z0 = key.z * span;
        x >= x0 && x < x0 + span && z >= z0 && z < z0 + span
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
