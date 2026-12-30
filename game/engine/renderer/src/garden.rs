use crate::lighting::Shading;
use craftverse_engine::{
    benchmark::{Courtyard, LAMP},
    mesh::Face,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

pub type Instance = [f32; 11];
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Garden(pub(crate) Courtyard);

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Garden {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Self {
        Self(Courtyard::default())
    }

    #[cfg(target_arch = "wasm32")]
    pub fn edit(&mut self) -> Result<(), JsValue> {
        Ok(self.0.advance()?)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn receipt(&self) -> String {
        self.0.receipt()
    }

    pub fn remesh(&mut self) -> u32 {
        self.0.remesh();
        self.0.faces.len() as u32
    }
}

impl Garden {
    pub fn instances(&self, shading: Shading) -> Vec<Instance> {
        self.0
            .faces
            .iter()
            .map(|q| {
                let [x, y, z] = q.block.0.map(|n| n as f32);
                let color = self.0.colors[&q.block];
                let [_, r, g, b] = color.to_be_bytes();
                let base = [r, g, b].map(|n| f32::from(n) / 255.);
                let [r, g, b] = if color == LAMP {
                    base
                } else {
                    shading.tint(&self.0.lights, q.block, q.face, base)
                };
                let [a, b1, c, d] = if color == LAMP {
                    [1.; 4]
                } else {
                    shading.corners(&self.0.world, q.block, q.face)
                };
                let face = Face::ALL.iter().position(|&f| f == q.face).unwrap();
                [x, y, z, face as f32, r, g, b, a, b1, c, d]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craftverse_engine::{
        coords::{Block, Section},
        lighting::Lighting,
        world::ChunkPos,
    };
    #[test]
    fn shading_is_repeatable_and_leaves_voxels_and_light_unchanged() {
        let mut garden = Garden::new();
        assert!(garden.remesh() > 0);
        let noon = Shading {
            minute: 720,
            daylight_cycle: true,
            ambient_occlusion: true,
        };
        let night = Shading { minute: 0, ..noon };
        let plain = Shading {
            ambient_occlusion: false,
            ..noon
        };
        let day = garden.instances(noon);
        let dark = garden.instances(night);
        assert_ne!(day, dark);
        assert_eq!(
            dark,
            garden.instances(Shading {
                minute: 1440,
                ..night
            })
        );
        assert_eq!(
            day,
            garden.instances(Shading {
                daylight_cycle: false,
                ..night
            })
        );
        assert_ne!(day, garden.instances(plain));
        assert!(
            garden
                .instances(plain)
                .iter()
                .all(|row| row[7..] == [1.; 4])
        );
        assert_eq!(
            noon.corners(&garden.0.world, Block([6, 2, 5]), Face::PosY),
            [0.63, 1., 0.63, 1.]
        );
        assert_eq!(day, garden.instances(noon));
        assert_eq!(garden.0.world.revision(ChunkPos(0, 0)), Some(0));
        assert_eq!(
            garden.0.lights,
            Lighting::rebuild(&garden.0.world, [Section([0, 0, 0])]).unwrap()
        );
    }
}
