//! Browser rendering is a separate module so headless hosts need no GPU imports.
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
mod island;
