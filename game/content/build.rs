// Keep native and WebAssembly hosts on the same data/blocks directory as Vite.
use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=data/blocks");
    let mut names = fs::read_dir("data/blocks")
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|file| file.ends_with(".json"))
        .collect::<Vec<_>>();
    names.sort();
    let mut files = String::from(
        "&[Source{path:\"data/worldgen.json\",json:OFFICIAL.1}, Source{path:\"data/workshop.json\",json:include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/data/workshop.json\"))},",
    );
    for name in names {
        let path = format!("data/blocks/{name}");
        files.push_str(&format!("Source{{path:{path:?},json:include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/\",{path:?}))}},"));
    }
    files.push(']');
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("blocks.rs"),
        files,
    )
    .unwrap();
}
