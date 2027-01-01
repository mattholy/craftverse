//! Host-supplied package metadata and content. No filesystem or code execution.
mod manifest;
pub use manifest::{Kind, Manifest, Script};

mod resolve;
pub use resolve::{Lock, Locked, Package, ResolveError, resolve};

mod load;
pub use load::{Active, LoadError};
mod permissions;

mod effect;
pub use effect::validate_effect;
mod layers;
pub use layers::{Layers, Origin, Profile};
