//! Texture slots and default resources. Pure pixels; no GPU types.
//!
//! Texture names use the same stable ID scheme as blocks. A missing name
//! resolves to the diagnostic placeholder, and replacing one texture never
//! changes any name or slot, so block identity survives resource swaps.

use crate::registry::StableId;
use std::collections::BTreeMap;

/// One RGBA8 tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TextureError {
    Empty,
    Length { expected: usize, actual: usize },
}

impl Texture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, TextureError> {
        if width == 0 || height == 0 {
            return Err(TextureError::Empty);
        }
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(TextureError::Length {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// Magenta/black checker shown wherever a texture is missing.
    pub fn placeholder() -> Self {
        const CELL: u32 = 4;
        let mut rgba = Vec::with_capacity(8 * 8 * 4);
        for y in 0..8 {
            for x in 0..8 {
                rgba.extend_from_slice(if (x / CELL + y / CELL) % 2 == 0 {
                    &[255, 0, 255, 255]
                } else {
                    &[0, 0, 0, 255]
                });
            }
        }
        Self {
            width: 8,
            height: 8,
            rgba,
        }
    }
}

/// Box-filtered mip levels from `base` down to 1×1, level 0 first. Each level
/// only mixes texels of its own tile, so mip sampling can never pull colours
/// from an adjacent material.
pub fn mip_chain(base: &Texture) -> Vec<Texture> {
    let mut levels = vec![base.clone()];
    while levels.last().is_some_and(|t| t.width > 1 || t.height > 1) {
        let src = levels.last().unwrap();
        let width = (src.width / 2).max(1);
        let height = (src.height / 2).max(1);
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            let y0 = y * src.height / height;
            let y1 = ((y + 1) * src.height / height).max(y0 + 1);
            for x in 0..width {
                let x0 = x * src.width / width;
                let x1 = ((x + 1) * src.width / width).max(x0 + 1);
                let mut sum = [0u32; 4];
                let mut count = 0u32;
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let at = ((sy * src.width + sx) * 4) as usize;
                        // Transparent texels carry no colour into the mip. Store
                        // straight RGBA again so cutouts keep their original hue.
                        let opacity = u32::from(src.rgba[at + 3]);
                        for (c, channel) in src.rgba[at..at + 3].iter().enumerate() {
                            sum[c] += u32::from(*channel) * opacity;
                        }
                        sum[3] += opacity;
                        count += 1;
                    }
                }
                let alpha = sum[3];
                rgba.extend(sum[..3].iter().map(|s| (s / alpha.max(1)) as u8));
                rgba.push((alpha / count) as u8);
            }
        }
        levels.push(Texture::new(width, height, rgba).unwrap());
    }
    levels
}

/// Position in the texture set. Slot 0 is always the placeholder default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextureSlot(u32);

impl TextureSlot {
    pub const DEFAULT: Self = Self(0);

    pub fn index(self) -> u32 {
        self.0
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum IndexError {
    Duplicate(String),
    Unknown(String),
}

/// Named textures with a builtin default for every missing name.
#[derive(Clone, Debug)]
pub struct TextureIndex {
    names: Vec<StableId>,
    lookup: BTreeMap<StableId, u32>,
    textures: Vec<Texture>,
}

impl Default for TextureIndex {
    fn default() -> Self {
        Self {
            names: Vec::new(),
            lookup: BTreeMap::new(),
            textures: vec![Texture::placeholder()],
        }
    }
}

impl TextureIndex {
    pub fn insert(&mut self, name: StableId, texture: Texture) -> Result<TextureSlot, IndexError> {
        if self.lookup.contains_key(&name) {
            return Err(IndexError::Duplicate(name.as_str().to_owned()));
        }
        let slot = self.textures.len() as u32;
        self.lookup.insert(name.clone(), slot);
        self.names.push(name);
        self.textures.push(texture);
        Ok(TextureSlot(slot))
    }

    /// Swap the pixels behind one name. Names and slots never change.
    pub fn replace(&mut self, name: &str, texture: Texture) -> Result<Texture, IndexError> {
        let slot = *self
            .lookup
            .get(name)
            .ok_or_else(|| IndexError::Unknown(name.to_owned()))?;
        Ok(std::mem::replace(
            &mut self.textures[slot as usize],
            texture,
        ))
    }

    /// Unknown names resolve to the placeholder default.
    pub fn slot(&self, name: &str) -> TextureSlot {
        self.lookup
            .get(name)
            .map(|&slot| TextureSlot(slot))
            .unwrap_or(TextureSlot::DEFAULT)
    }

    pub fn is_missing(&self, name: &str) -> bool {
        !self.lookup.contains_key(name)
    }

    pub fn texture(&self, slot: TextureSlot) -> &Texture {
        &self.textures[slot.0 as usize]
    }

    /// Every texture in slot order: placeholder first, then each name.
    pub fn layers(&self) -> &[Texture] {
        &self.textures
    }

    pub fn names(&self) -> &[StableId] {
        &self.names
    }

    /// Which of `required` still fall back to the placeholder.
    pub fn unresolved<'a>(
        &self,
        required: impl IntoIterator<Item = &'a StableId>,
    ) -> Vec<&'a StableId> {
        required
            .into_iter()
            .filter(|name| self.is_missing(name.as_str()))
            .collect()
    }
}
