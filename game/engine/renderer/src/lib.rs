//! Browser rendering is a separate module so headless hosts need no GPU imports.
#[cfg(target_arch = "wasm32")]
mod browser;
pub mod graph;
#[cfg(any(target_arch = "wasm32", test))]
mod island;
#[cfg(any(target_arch = "wasm32", test))]
mod material;
