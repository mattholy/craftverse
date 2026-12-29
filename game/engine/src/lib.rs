pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(target_arch = "wasm32")]
mod browser {
    #[unsafe(no_mangle)]
    pub extern "C" fn cv_abi() -> u32 {
        1
    }
}
