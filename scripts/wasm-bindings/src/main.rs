// Keep the bindgen tool and runtime in the same lock file on all build hosts.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(args.next().ok_or("missing renderer WASM path")?)
        .out_name("gpu")
        .web(true)?
        .generate(args.next().ok_or("missing output directory")?)?;
    Ok(())
}
