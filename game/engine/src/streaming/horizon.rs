use super::{SAMPLE_STEP, TILE_SIDE};
use crate::{
    terrain::{Material, dimensions::Dimension},
    world::ChunkPos,
};

/// A 512 m, half-open tile sampled on the same signed world lattice as
/// the full-resolution surface. Low 16 bits: signed height, then water/snow
/// flags. i32::MIN denotes open space. No chunk history or voxel allocation.
pub fn horizon_tile(d: &Dimension<'_>, tile: ChunkPos) -> Option<Box<[i32]>> {
    let origin = |n: i64| n.checked_mul(TILE_SIDE * SAMPLE_STEP);
    let (x0, z0) = (origin(tile.0)?, origin(tile.1)?);
    let mut data = vec![i32::MIN; (TILE_SIDE * TILE_SIDE) as usize];
    for dz in 0..TILE_SIDE {
        for dx in 0..TILE_SIDE {
            let (x, z) = (x0 + dx * SAMPLE_STEP, z0 + dz * SAMPLE_STEP);
            let Some(s) = d.exposed(x, z) else {
                continue;
            };
            let flags = match s.material {
                Some(Material::Water) => 1 << 16,
                Some(Material::Snow | Material::Ice) => 2 << 16,
                Some(Material::Lava) => 4 << 16,
                _ => 0,
            };
            data[(dz * TILE_SIDE + dx) as usize] =
                flags | i32::from(i16::try_from(s.at.0[1]).ok()? as u16);
        }
    }
    Some(data.into_boxed_slice())
}
