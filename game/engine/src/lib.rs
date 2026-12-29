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
    type Error;
    fn load(&self) -> Result<Scene, Self::Error>;
}

/// Rendering consumes a copy and cannot mutate the simulation.
pub trait Renderer {
    type Error;
    fn render(&mut self, snapshot: Snapshot) -> Result<(), Self::Error>;
}

/// Dropping the registration must detach callbacks and stop all host work.
pub trait Host {
    type Registration;
    fn activate(&mut self) -> Self::Registration;
}

mod lifecycle;
pub use lifecycle::{Engine, LifecycleError};
