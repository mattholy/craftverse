mod world;
use craftverse_engine::localization::Messages;
use std::{env, fs, io, path::PathBuf, process::ExitCode};

fn run(messages: &Messages) -> Result<(), String> {
    if env::args_os().nth(1).as_deref() == Some("--serve".as_ref()) {
        let mut args = env::args_os().skip(2);
        let usage = || messages.text("usage").to_owned();
        let port: u16 = args
            .next()
            .unwrap_or_else(|| "0".into())
            .to_str()
            .ok_or_else(usage)?
            .parse()
            .map_err(|_| usage())?;
        let seed: u64 = args
            .next()
            .unwrap_or_else(|| "42".into())
            .to_str()
            .ok_or_else(usage)?
            .parse()
            .map_err(|_| usage())?;
        if args.next().is_some() {
            return Err(usage());
        }
        let play = world::open(io::stdin().lock(), seed).ok_or(messages.text("world"))?;
        let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, port))
            .map_err(|_| messages.text("listen"))?;
        let addr = socket.local_addr().map_err(|_| messages.text("listen"))?;
        println!(
            "{} {}",
            messages.with_value("ready", &play.instance()),
            addr
        );
        loop {
            std::thread::park();
        }
    }
    let version = option_env!("CV_VERSION").unwrap_or(craftverse_engine::VERSION);
    let sha = option_env!("GITHUB_SHA").unwrap_or_else(|| messages.text("unknown"));
    println!(
        "{} {version} {sha} {} {}",
        messages.text("banner"),
        env::consts::OS,
        env::consts::ARCH
    );
    // The final line is a machine-readable packaging probe status.
    if env::args_os().nth(1).as_deref() == Some("--probe".as_ref()) {
        let dir = PathBuf::from(env::args_os().nth(2).ok_or(messages.text("directory"))?);
        let storage = |e: io::Error| messages.with_value("storage", &e.to_string());
        fs::create_dir_all(&dir).map_err(storage)?;
        let file = dir.join("s1-probe.txt");
        let status = match fs::read_to_string(&file) {
            Ok(value) if value == "craftverse-s1" => "restored",
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::write(file, "craftverse-s1").map_err(storage)?;
                "created"
            }
            Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(storage(e)),
            _ => return Err(messages.text("invalid").to_owned()),
        };
        println!("{}\n{status}", messages.text(status));
    }
    Ok(())
}

fn main() -> ExitCode {
    let messages = Messages::from_env(
        "server",
        include_str!("../localization/zh-CN.json"),
        include_str!("../localization/en-US.json"),
    );
    match run(&messages) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
