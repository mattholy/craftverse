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
