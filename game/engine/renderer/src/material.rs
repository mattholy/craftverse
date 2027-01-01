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

pub(crate) use craftverse_engine::registry::MaterialQueue as Kind;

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
    pub kind: Kind,
}

// CPU state outlives an individual renderer, including a failed device retry.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[derive(Clone)]
pub struct Materials {
    pub(crate) index: TextureIndex,
    pub(crate) quads: Vec<Quad>,
}

impl Default for Materials {
    fn default() -> Self {
        let mut index = TextureIndex::default();
        index
            .insert(
                key("lab:block:grass"),
                pattern([79, 143, 63], [93, 163, 76]),
            )
            .unwrap();
        index
            .insert(
                key("lab:block:stone"),
                pattern([124, 127, 136], [106, 109, 118]),
            )
            .unwrap();
        index
            .insert(key("lab:block:ink"), solid([0, 0, 0, 255]))
            .unwrap();
        index
            .insert(key("lab:block:chalk"), solid([255, 255, 255, 255]))
            .unwrap();
        index
            .insert(
                key("lab:block:leaves"),
                tile(|x, y| {
                    if (x + 3 * y) % 7 < 2 {
                        [0, 0, 0, 0]
                    } else {
                        [47, 122, 51, 255]
                    }
                }),
            )
            .unwrap();
        index
            .insert(key("lab:block:glass"), solid([159, 216, 232, 115]))
            .unwrap();
        index
            .insert(key("lab:block:water"), solid([47, 111, 208, 190]))
            .unwrap();

        let mut quads = Vec::new();
        let mut add = |x: f32, y: f32, z: f32, name: &str, kind: Kind| {
            quads.push(Quad {
                pos: [x, y, z],
                size: 1.,
                tint: [1., 1., 1.],
                alpha: 1.,
                name: key(name),
                kind,
            })
        };
        // Calibration strip of adjacent black and white tiles receding in +Z.
        for z in 0..16 {
            add(
                0.,
                0.,
                z as f32,
                if z % 2 == 0 {
                    "lab:block:ink"
                } else {
                    "lab:block:chalk"
                },
                Kind::Opaque,
            );
            add(
                1.,
                0.,
                z as f32,
                if z % 2 == 0 {
                    "lab:block:chalk"
                } else {
                    "lab:block:ink"
                },
                Kind::Opaque,
            );
        }
        // Sample cluster beside the strip. The placeholder block sits on the
        // +X edge so the close-up view faces it without occluders.
        add(6., 0., 0., "lab:block:grass", Kind::Opaque);
        add(6., 0., 2., "lab:block:stone", Kind::Opaque);
        add(7., 0., 1., "lab:block:moss_brick", Kind::Opaque);
        add(7., 0., 3., "lab:block:grass", Kind::Opaque);
        // Overlap stack seen from +X: stone, water, glass and leaves share one
        // screen column so the three queues visibly composite.
        add(7., 0., 5., "lab:block:stone", Kind::Opaque);
        add(8., 0., 5., "lab:block:water", Kind::Translucent);
        add(9., 0., 5., "lab:block:glass", Kind::Translucent);
        add(10., 0., 5., "lab:block:leaves", Kind::Cutout);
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

    /// Stage pixels independently of the world used for device recovery.
    pub fn replacing(
        &self,
        name: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<Materials, String> {
        let mut next = self.clone();
        next.replace(name, width, height, rgba)?;
        Ok(next)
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
            return Err(format!("cv:textureSize:{TILE}"));
        }
        let texture =
            Texture::new(width, height, rgba.to_vec()).map_err(|e| format!("cv:data:{e:?}"))?;
        self.index
            .replace(name, texture)
            .map(|_| ())
            .map_err(|e| format!("cv:replace:{e:?}"))
    }

    /// Per-instance GPU rows of one queue: position and size, tint and alpha,
    /// tile slot.
    pub(crate) fn instances(&self, kind: Kind) -> Vec<[f32; 12]> {
        self.quads
            .iter()
            .filter(|quad| quad.kind == kind)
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
        assert_eq!(materials.missing(), "lab:block:moss_brick");
        assert!(materials.keys().contains("lab:block:grass"));
        assert!(!materials.keys().contains("lab:block:moss_brick"));
        let rows = materials.instances(Kind::Opaque);
        for (row, quad) in rows
            .iter()
            .zip(materials.quads.iter().filter(|q| q.kind == Kind::Opaque))
        {
            let expected = materials.index.slot(quad.name.as_str()).index() as f32;
            assert_eq!(row[8], expected);
        }
        let moss = materials
            .quads
            .iter()
            .position(|quad| quad.name.as_str() == "lab:block:moss_brick")
            .unwrap();
        let opaque = materials
            .quads
            .iter()
            .enumerate()
            .filter(|(_, q)| q.kind == Kind::Opaque)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        let row = opaque.iter().position(|&i| i == moss).unwrap();
        assert_eq!(
            rows[row][8], 0.,
            "missing names sample the placeholder layer"
        );
    }

    #[test]
    fn queues_split_the_scene_into_three_ordered_batches() {
        let materials = Materials::new();
        let sizes = Kind::ALL.map(|kind| materials.instances(kind).len());
        assert_eq!(sizes[1], 1, "the leaves cube is the only cutout");
        assert_eq!(sizes[2], 2, "water and glass are translucent");
        assert_eq!(sizes.iter().sum::<usize>(), materials.quads.len());
    }

    #[test]
    fn replacement_keeps_names_and_rejects_bad_payloads() {
        let mut materials = Materials::new();
        let before = materials.keys();
        let rows = materials.instances(Kind::Opaque);
        let orange = [224u8, 138, 44, 255].repeat((TILE * TILE) as usize);
        let slot = materials.index.slot("lab:block:grass");
        let candidate = materials
            .replacing("lab:block:grass", TILE, TILE, &orange)
            .unwrap();
        assert_ne!(materials.index.texture(slot).rgba, orange);
        assert_eq!(candidate.index.texture(slot).rgba, orange);
        materials = candidate;
        assert_eq!(materials.keys(), before);
        assert_eq!(materials.instances(Kind::Opaque), rows);

        assert!(materials.replace("lab:block:grass", 4, 4, &orange).is_err());
        assert!(
            materials
                .replace("lab:block:grass", TILE, TILE, &[0, 0, 0])
                .is_err()
        );
        assert!(
            materials
                .replace("lab:block:absent", TILE, TILE, &orange)
                .is_err()
        );
        assert_eq!(materials.keys(), before);
    }
}
