use super::{Key, Layer, Priority, Scope, View};
use crate::{coords::SIDE, world::ChunkPos};
use std::collections::{BTreeMap, BTreeSet};

pub const TILE_SIDE: i64 = 16;
pub const SAMPLE_STEP: i64 = 32;
pub const TILE_CHUNKS: i64 = TILE_SIDE * SAMPLE_STEP / SIDE;

/// Horizontal Chebyshev radii in chunks. None disables just that layer.
#[derive(Debug, Clone, Copy)]
pub struct Radii {
    pub simulation: Option<u16>,
    pub detail: Option<u16>,
    pub horizon: Option<u16>,
}

impl Default for Radii {
    fn default() -> Self {
        Self {
            simulation: Some(6),
            detail: Some(12),
            horizon: Some(256),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WindowLimits {
    pub simulation: usize,
    pub sections: usize,
    pub tiles: usize,
}
impl Default for WindowLimits {
    fn default() -> Self {
        Self {
            simulation: 1024,
            sections: 2048,
            tiles: 8192,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowError {
    Simulation,
    Detail,
    Horizon,
    OutOfRange,
}

#[derive(Debug)]
pub struct Window {
    center: ChunkPos,
    scope: Scope,
    active: BTreeSet<ChunkPos>,
    work: BTreeMap<Key, Priority>,
}

fn square(
    center: ChunkPos,
    radius: Option<u16>,
    span: i64,
    limit: usize,
    err: WindowError,
    mut visit: impl FnMut(ChunkPos),
) -> Result<(), WindowError> {
    let Some(r) = radius.map(i64::from) else {
        return Ok(());
    };
    let axis = |n: i64| -> Result<_, WindowError> {
        let lo = n.checked_sub(r).ok_or(WindowError::OutOfRange)?;
        let hi = n.checked_add(r).ok_or(WindowError::OutOfRange)?;
        if lo.checked_mul(SIDE).is_none() || hi.checked_mul(SIDE).is_none() {
            return Err(WindowError::OutOfRange);
        }
        Ok((lo.div_euclid(span), hi.div_euclid(span)))
    };
    let (x0, x1) = axis(center.0)?;
    let (z0, z1) = axis(center.1)?;
    if ((x1 - x0 + 1) * (z1 - z0 + 1)) as u64 > limit as u64 {
        return Err(err);
    }
    for x in x0..=x1 {
        for z in z0..=z1 {
            visit(ChunkPos(x, z));
        }
    }
    Ok(())
}

impl View {
    /// The host selects a vertical band. Never enumerate the whole world height.
    pub fn window(
        self,
        scope: Scope,
        section_y: i64,
        radii: Radii,
        limits: WindowLimits,
    ) -> Result<Window, WindowError> {
        let mut active = BTreeSet::new();
        let mut work = BTreeMap::new();
        square(
            self.center,
            radii.simulation,
            1,
            limits.simulation,
            WindowError::Simulation,
            |p| {
                active.insert(p);
            },
        )?;
        if radii.detail.is_some() && section_y.checked_mul(SIDE).is_none() {
            return Err(WindowError::OutOfRange);
        }
        square(
            self.center,
            radii.detail,
            1,
            limits.sections,
            WindowError::Detail,
            |pos| {
                work.insert(
                    Key {
                        scope: scope.clone(),
                        pos,
                        layer: Layer::Section(section_y),
                    },
                    self.priority(pos),
                );
            },
        )?;
        square(
            self.center,
            radii.horizon,
            TILE_CHUNKS,
            limits.tiles,
            WindowError::Horizon,
            |pos| {
                let nearest =
                    |n: i64, t: i64| n.clamp(t * TILE_CHUNKS, t * TILE_CHUNKS + TILE_CHUNKS - 1);
                let relative =
                    ChunkPos(nearest(self.center.0, pos.0), nearest(self.center.1, pos.1));
                work.insert(
                    Key {
                        scope: scope.clone(),
                        pos,
                        layer: Layer::Horizon,
                    },
                    self.priority(relative),
                );
            },
        )?;
        Ok(Window {
            center: self.center,
            scope,
            active,
            work,
        })
    }
}

impl Window {
    pub fn scope(&self) -> &Scope {
        &self.scope
    }
    pub fn active(&self) -> &BTreeSet<ChunkPos> {
        &self.active
    }
    pub fn work(&self) -> &BTreeMap<Key, Priority> {
        &self.work
    }

    /// Opt in when the host has section snapshots for mesh building.
    pub fn with_meshes(self) -> Self {
        self.with_mesh_radius(2)
    }

    /// Replace the mesh subwindow, clipped to the available detail sections.
    /// The host may shrink it independently under pressure.
    pub fn with_mesh_radius(mut self, radius: u16) -> Self {
        self.work
            .retain(|key, _| !matches!(key.layer, Layer::Mesh(_)));
        let radius = u64::from(radius);
        let meshes: Vec<_> = self
            .work
            .iter()
            .filter_map(|(k, p)| {
                let Layer::Section(y) = k.layer else {
                    return None;
                };
                if k.pos
                    .0
                    .abs_diff(self.center.0)
                    .max(k.pos.1.abs_diff(self.center.1))
                    > radius
                {
                    return None;
                }
                Some((
                    Key {
                        layer: Layer::Mesh(y),
                        ..k.clone()
                    },
                    *p,
                ))
            })
            .collect();
        self.work.extend(meshes);
        self
    }
}
