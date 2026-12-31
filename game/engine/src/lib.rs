pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(target_arch = "wasm32")]
mod browser;

#[cfg(test)]
mod tests {
    #[test]
    fn headless_reports_workspace_version() {
        assert_eq!(super::VERSION, env!("CARGO_PKG_VERSION"));
        assert!(!super::VERSION.is_empty());
    }
}

pub use craftverse_simulation::{Scene, Simulation, Snapshot};

/// Storage adapters load an existing scene without creating a replacement.
pub trait SceneStore {
    fn load(&self) -> Result<Scene, EngineError>;
}

/// Rendering consumes a copy and cannot mutate the simulation.
pub trait Renderer {
    fn render(&mut self, snapshot: RenderSnapshot) -> Result<(), EngineError>;
}

/// Dropping the registration must detach callbacks and stop all host work.
pub trait Host {
    type Registration;
    fn activate(&mut self) -> Self::Registration;
}

mod lifecycle;
pub use lifecycle::Engine;
mod error;
pub use error::{EngineError, Recovery};

mod clock;
pub use clock::{FixedClock, FrameReport};

mod input;
pub use craftverse_simulation::{Input, Player};
pub use input::{InputSession, QueueError};

mod render;
pub use craftverse_simulation::coords;
pub use render::RenderSnapshot;
mod camera;
pub use camera::Camera;
pub use craftverse_simulation::bounds::WorldBounds;
pub use craftverse_simulation::random;
pub mod benchmark;
pub mod crafting;
pub mod entities;
pub mod inventory;
pub mod lighting;
#[cfg(not(target_arch = "wasm32"))]
pub mod localization;
pub mod mesh;
pub mod mod_host;
pub mod navigation;
pub mod network;
pub mod packs;
pub mod physics;
pub mod processing;
pub mod registry;
pub mod save;
pub mod schedule;
pub mod streaming;
pub mod terrain;
pub mod texture;
pub mod wire;
pub mod workshop;
pub mod world;
