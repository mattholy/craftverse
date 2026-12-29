//! Textured lab scene. Pure CPU state; GPU types stay in `browser`.
use craftverse_engine::{
    registry::StableId,
    texture::{Texture, TextureIndex},
};
use std::collections::BTreeSet;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Every tile in the lab is one layer of the texture array.
pub const TILE: u32 = 8;

fn key(value: &str) -> StableId {
    value.to_owned().try_into().unwrap()
}

fn tile(pixels: impl Fn(u32, u32) -> [u8; 4]) -> Texture {
    let mut rgba = Vec::with_capacity((TILE * TILE * 4) as usize);
    for y in 0..TILE {
        for x in 0..TILE {
            rgba.extend_from_slice(&pixels(x, y));
        }
    }
    Texture::new(TILE, TILE, rgba).unwrap()
}

/// Two-tone pixel pattern so sampling and mip behaviour stays visible.
fn pattern(base: [u8; 3], mark: [u8; 3]) -> Texture {
    tile(|x, y| {
        let c = if (x / 2 + y / 2) % 2 == 0 { base } else { mark };
        [c[0], c[1], c[2], 255]
    })
}

fn solid(color: [u8; 4]) -> Texture {
    tile(|_, _| color)
}

/// One textured cube of the lab scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Quad {
    pub pos: [f32; 3],
    pub size: f32,
    pub tint: [f32; 3],
    pub alpha: f32,
    pub name: StableId,
}

// CPU state outlives an individual renderer, including a failed device retry.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Materials {
    pub(crate) index: TextureIndex,
    pub(crate) quads: Vec<Quad>,
}

impl Default for Materials {
    fn default() -> Self {
        let mut index = TextureIndex::default();
        index
            .insert(key("lab:grass"), pattern([79, 143, 63], [93, 163, 76]))
            .unwrap();
        index
            .insert(key("lab:stone"), pattern([124, 127, 136], [106, 109, 118]))
            .unwrap();
        index.insert(key("lab:ink"), solid([0, 0, 0, 255])).unwrap();
        index
            .insert(key("lab:chalk"), solid([255, 255, 255, 255]))
            .unwrap();

        let mut quads = Vec::new();
        let mut add = |x: f32, y: f32, z: f32, name: &str| {
            quads.push(Quad {
                pos: [x, y, z],
                size: 1.,
                tint: [1., 1., 1.],
                alpha: 1.,
                name: key(name),
            })
        };
        // Calibration strip of adjacent black and white tiles receding in +Z.
        for z in 0..16 {
            add(
                0.,
                0.,
                z as f32,
                if z % 2 == 0 { "lab:ink" } else { "lab:chalk" },
            );
            add(
                1.,
                0.,
                z as f32,
                if z % 2 == 0 { "lab:chalk" } else { "lab:ink" },
            );
        }
        // Sample cluster beside the strip. The placeholder block sits on the
        // +X edge so the close-up view faces it without occluders.
        add(6., 0., 0., "lab:grass");
        add(6., 0., 2., "lab:stone");
        add(7., 0., 1., "lab:moss_brick");
        add(7., 0., 3., "lab:grass");
        Self { index, quads }
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Materials {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registered texture names in slot order. Stable across replacements.
    pub fn keys(&self) -> String {
        self.index
            .names()
            .iter()
            .map(|name| name.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Scene names that still fall back to the placeholder texture.
    pub fn missing(&self) -> String {
        self.index
            .unresolved(self.quads.iter().map(|quad| &quad.name))
            .into_iter()
            .map(|name| name.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Swap one tile's pixels. Names, slots and block IDs never change.
    pub fn replace(
        &mut self,
        name: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), String> {
        if width != TILE || height != TILE {
            return Err(format!("尺寸不匹配：实验室贴图为 {TILE}×{TILE}"));
        }
        let texture = Texture::new(width, height, rgba.to_vec())
            .map_err(|e| format!("贴图数据无效：{e:?}"))?;
        self.index
            .replace(name, texture)
            .map(|_| ())
            .map_err(|e| format!("替换失败：{e:?}"))
    }

    /// Per-instance GPU rows: position and size, tint and alpha, tile slot.
    pub(crate) fn instances(&self) -> Vec<[f32; 12]> {
        self.quads
            .iter()
            .map(|quad| {
                let slot = self.index.slot(quad.name.as_str()).index() as f32;
                let [r, g, b] = quad.tint;
                [
                    quad.pos[0],
                    quad.pos[1],
                    quad.pos[2],
                    quad.size,
                    r,
                    g,
                    b,
                    quad.alpha,
                    slot,
                    0.,
                    0.,
                    0.,
                ]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_names_keep_missing_placeholder_visible() {
        let materials = Materials::new();
        assert_eq!(materials.missing(), "lab:moss_brick");
        assert!(materials.keys().contains("lab:grass"));
        assert!(!materials.keys().contains("lab:moss_brick"));
        let rows = materials.instances();
        assert_eq!(rows.len(), materials.quads.len());
        for (row, quad) in rows.iter().zip(&materials.quads) {
            let expected = materials.index.slot(quad.name.as_str()).index() as f32;
            assert_eq!(row[8], expected);
        }
        let moss = materials
            .quads
            .iter()
            .position(|quad| quad.name.as_str() == "lab:moss_brick")
            .unwrap();
        assert_eq!(
            rows[moss][8], 0.,
            "missing names sample the placeholder layer"
        );
    }

    #[test]
    fn replacement_keeps_names_and_rejects_bad_payloads() {
        let mut materials = Materials::new();
        let before = materials.keys();
        let rows = materials.instances();
        let orange = [224u8, 138, 44, 255].repeat((TILE * TILE) as usize);
        materials.replace("lab:grass", TILE, TILE, &orange).unwrap();
        assert_eq!(materials.keys(), before);
        assert_eq!(materials.instances(), rows);

        assert!(materials.replace("lab:grass", 4, 4, &orange).is_err());
        assert!(
            materials
                .replace("lab:grass", TILE, TILE, &[0, 0, 0])
                .is_err()
        );
        assert!(
            materials
                .replace("lab:absent", TILE, TILE, &orange)
                .is_err()
        );
        assert_eq!(materials.keys(), before);
    }
}
