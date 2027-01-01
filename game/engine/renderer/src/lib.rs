//! Browser rendering is a separate module so headless hosts need no GPU imports.
#[cfg(target_arch = "wasm32")]
mod avatar;
#[cfg(target_arch = "wasm32")]
mod bloom;
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(any(target_arch = "wasm32", test))]
mod garden;
pub mod graph;
#[cfg(any(target_arch = "wasm32", test))]
mod island;
pub mod lighting;
#[cfg(any(target_arch = "wasm32", test))]
mod material;
#[cfg(target_arch = "wasm32")]
mod play_tiles;
pub use craftverse_session as play;
pub mod post;
#[cfg(any(target_arch = "wasm32", test))]
mod valley;
