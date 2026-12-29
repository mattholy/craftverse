pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(target_arch = "wasm32")]
mod browser {
    const BUILD: &str = match option_env!("CV_VERSION") {
        Some(version) => version,
        None => "local-dev",
    };

    const SHA: &str = match option_env!("GITHUB_SHA") {
        Some(sha) => sha,
        None => "unknown",
    };
    #[unsafe(no_mangle)]
    pub extern "C" fn cv_sha_ptr() -> *const u8 {
        SHA.as_ptr()
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn cv_sha_len() -> usize {
        SHA.len()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn cv_build_ptr() -> *const u8 {
        BUILD.as_ptr()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn cv_build_len() -> usize {
        BUILD.len()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn cv_abi() -> u32 {
        1
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn headless_reports_workspace_version() {
        assert_eq!(super::VERSION, env!("CARGO_PKG_VERSION"));
        assert!(!super::VERSION.is_empty());
    }
}
