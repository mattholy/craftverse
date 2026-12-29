use std::{env, fs, io, path::PathBuf};
fn main() -> io::Result<()> {
    let version = option_env!("CV_VERSION").unwrap_or(craftverse_engine::VERSION);
    let sha = option_env!("GITHUB_SHA").unwrap_or("unknown");
    println!(
        "Craftverse headless probe {version} {sha} {} {}",
        env::consts::OS,
        env::consts::ARCH
    );
    // Isolated storage probe only. Never open player worlds.
    if env::args_os().nth(1).as_deref() == Some("--probe".as_ref()) {
        let dir = PathBuf::from(env::args_os().nth(2).expect("missing probe directory"));
        fs::create_dir_all(&dir)?;
        let file = dir.join("s1-probe.txt");
        match fs::read_to_string(&file) {
            Ok(value) if value == "craftverse-s1" => println!("restored"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::write(file, "craftverse-s1")?;
                println!("created");
            }
            _ => return Err(io::Error::other("invalid probe data")),
        }
    }
    Ok(())
}
