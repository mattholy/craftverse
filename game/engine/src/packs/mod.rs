//! Host-supplied package metadata and content. No filesystem or code execution.
mod manifest;
pub use manifest::{Kind, Manifest, Script};
