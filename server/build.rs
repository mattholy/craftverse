// Embed only the built panel. Rust-only SDK and probe builds don't need Node.
use std::{env, fs, path::Path};
fn main() {
    let dist = Path::new("panel/dist");
    let out = env::var_os("OUT_DIR").unwrap();
    let out = Path::new(&out);
    println!("cargo:rerun-if-changed=panel/dist");
    let files = [
        ("index.html", "text/html; charset=utf-8"),
        ("panel.js", "text/javascript; charset=utf-8"),
        ("style.css", "text/css; charset=utf-8"),
    ];
    let mut assets = String::from("&[");
    if files.iter().all(|(name, _)| dist.join(name).is_file()) {
        for (name, mime) in files {
            // A parallel Vite build may clean dist while rustc is still running.
            fs::copy(dist.join(name), out.join(name)).unwrap();
            assets.push_str(&format!(
                "({name:?},{mime:?},include_bytes!({name:?}) as &[u8]),"
            ));
        }
    }
    assets.push(']');
    fs::write(out.join("panel.rs"), assets).unwrap();
}
