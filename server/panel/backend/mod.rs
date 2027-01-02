mod auth;
mod console;
mod packs;
pub(crate) use console::Console;
mod events;
mod game;
mod identity;
mod mcp;
mod public;
use crate::players::Players;
use auth::Auth;
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Path as Route, State},
    http::{HeaderMap, Request, StatusCode as Status, header as h},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use craftverse_engine::localization::Messages;
use game::Game;
pub use game::Library;
use identity::Administrator;
pub(crate) use packs::MAX_PLAN_BYTES;
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::net::TcpListener;

type Result<T> = std::result::Result<T, &'static str>;
type Shared = Arc<Panel>;
const ASSETS: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/panel.rs"));

pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let temp = path.with_extension(format!(
        "{:016x}.tmp",
        getrandom::u64().map_err(|_| io::ErrorKind::Other)?
    ));
    let mut file = opts.open(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        #[cfg(unix)]
        File::open(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
pub struct Panel {
    _lock: File,
    root: PathBuf,
    game: Mutex<Game>,
    changes: tokio::sync::watch::Sender<()>,
    auth: Arc<Mutex<Auth>>,
    administrator: Mutex<Administrator>,
    audit_pending: AtomicBool,
    audit_warning: String,
    public: public::Public,
    cookie: String,
    credentials: tokio::sync::Mutex<()>,
    downloads: tokio::sync::Semaphore,
}
pub struct Admission {
    pub players: Arc<Players>,
    pub catalog: game::Catalog,
    pub plan: Value,
    pub changed: tokio::sync::watch::Receiver<()>,
}

impl Panel {
    pub fn current(&self) -> Option<Admission> {
        // One snapshot for the catalog, cosmetics and change notification.
        let game = self.game.lock().ok()?;
        let r = game.running.as_ref()?;
        Some(Admission {
            players: r.players.clone(),
            catalog: r.catalog,
            plan: game.requirements()?,
            changed: r.players.watch_packages(),
        })
    }
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<()> {
        self.changes.subscribe()
    }
    pub fn shutdown(&self) -> Result<()> {
        let game = self.game.lock().map_err(|_| "failed")?;
        game.console.record("shutdown", "");
        if let Ok(players) = game.players() {
            players.shutdown()?;
        }
        Ok(())
    }
    fn status(&self, game: &Game, token: bool) -> Result<Value> {
        let mut status = game.status();
        let admin = self.administrator.lock().map_err(|_| "failed")?;
        status["audit"] = json!(admin.events);
        status["auditPending"] = json!(self.audit_pending.load(Ordering::Relaxed));
        status["token"] = json!(token);
        Ok(status)
    }
    fn audit(&self, source: &str, action: &str, target: Option<&str>) {
        // The effect is already committed. Don't encourage retries of a restart or
        // lose the only copy of a rotated token if the journal cannot be flushed.
        let pending = self
            .administrator
            .lock()
            .map_err(|_| "failed")
            .and_then(|mut admin| admin.record(&self.root, source, action, target))
            .is_err();
        if !self.audit_pending.swap(pending, Ordering::Relaxed) && pending {
            eprintln!("{}", self.audit_warning);
        }
        self.changes.send_replace(());
    }
    fn execute(&self, source: &str, action: &str, args: &Value) -> Result<Output> {
        let mut game = self.game.lock().map_err(|_| "failed")?;
        if args
            .get("expectedWorld")
            .is_some_and(|id| *id != json!(game.active().ok()))
        {
            return Err("missing");
        }
        let result = self.execute_in(&mut game, source, action, args);
        if let Err(reason) = &result
            && matches!(
                action,
                "create"
                    | "edit"
                    | "start"
                    | "stop"
                    | "delete"
                    | "install"
                    | "import"
                    | "command"
                    | "restart"
                    | "save"
                    | "export"
                    | "resource"
                    | "member"
                    | "profile"
            )
        {
            game.console.record("failed", public_code(reason));
        }
        result
    }
    fn execute_in(
        &self,
        game: &mut Game,
        source: &str,
        action: &str,
        args: &Value,
    ) -> Result<Output> {
        let get = |field: &str| args[field].as_str().ok_or("invalid");
        let mut audit = action;
        let mut target = None;
        let mut output = Output::Data(json!({}));
        match action {
            "status" => {
                let token = self.auth.try_lock().map_err(|_| "busy")?.token_enabled();
                return Ok(Output::Data(self.status(game, token)?));
            }
            "chat" => game.players()?.broadcast(get("text")?)?,
            "command" => {
                let line = get("text")?.trim();
                let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
                match command {
                    "/list" if rest.is_empty() => {
                        let online = game.players()?.snapshot()["online"].clone();
                        game.console.record("command", command);
                        return Ok(Output::Data(json!({"online":online})));
                    }
                    "/save" if rest.is_empty() => {
                        game.save(false)?;
                        audit = "save";
                    }
                    "/say" => {
                        game.players()?.broadcast(rest)?;
                        audit = "chat";
                    }
                    "/kick" | "/ban" | "/unban" => {
                        audit = &command[1..];
                        target = Some(rest);
                        game.players()?.moderate(rest, audit, &[])?;
                    }
                    _ => return Err("unsupported"),
                }
                game.console.record("command", command);
            }
            "member" => {
                let id = get("id")?;
                let permissions = match args.get("permissions") {
                    Some(value) => serde_json::from_value::<Vec<String>>(value.clone())
                        .map_err(|_| "invalid")?,
                    None => vec![],
                };
                audit = get("action")?;
                if (audit == "permissions") != args.get("permissions").is_some() {
                    return Err("invalid");
                }
                target = Some(id);
                game.players()?.moderate(id, audit, &permissions)?;
            }
            "save" => game.save(false)?,
            "create" | "import" => {
                let id = game.create(args, action == "import")?;
                self.audit(source, action, Some(&id));
                return Ok(Output::Data(json!({"id":id})));
            }
            "edit" => {
                let id = get("id")?;
                game.edit(id, args)?;
                target = Some(id);
            }
            "packageDetails" => return Ok(Output::Data(game.package_details())),
            "packageFiles" => {
                return Ok(Output::Data(
                    game.package_files(get("id")?, get("revision")?)?,
                ));
            }
            "uninstall" | "update" => {
                if (action == "update") != args.get("files").is_some() {
                    return Err("invalid");
                }
                target = Some(get("id")?);
                game.change_package(args)?;
            }
            "install" => {
                if !args["files"]["manifest.cv.json"].is_string() {
                    return Err("packageInvalid");
                }
                game.install(args)?;
            }
            "restart" => {
                let id = game.active()?.to_owned();
                game.activate(&id, true)?;
            }
            "export" => {
                let id = if args.get("id").is_some() {
                    get("id")?
                } else {
                    game.active()?
                };
                output = Output::File(game.export(id)?);
                target = Some(id);
            }
            "start" | "profile" | "stop" | "delete" => {
                let id = get("id")?;
                target = Some(id);
                match action {
                    "stop" => game.stop(id)?,
                    "delete" => game.delete(id)?,
                    _ => game.activate(id, false)?,
                }
            }
            "resource" => {
                let id = get("id")?;
                target = Some(id);
                game.resource(id, args["enabled"].as_bool().ok_or("invalid")?)?;
            }
            _ => return Err("unsupported"),
        }
        self.audit(source, audit, target);
        Ok(output)
    }
}
pub async fn start(
    messages: &Messages,
    library: Library,
    seed: u64,
    pin: [u8; 32],
    address: String,
) -> std::result::Result<(Shared, Option<String>), String> {
    if !ASSETS.iter().any(|(name, _, _)| *name == "index.html") {
        return Err(messages.text("panelBuild").into());
    }
    let bind = match env::var("CV_PANEL_BIND").as_deref() {
        Err(_) | Ok("127.0.0.1") => Ipv4Addr::LOCALHOST,
        Ok("0.0.0.0") => Ipv4Addr::UNSPECIFIED,
        _ => return Err(messages.text("panelPort").into()),
    };
    let port = env::var("CV_PANEL_PORT")
        .unwrap_or_else(|_| "8081".into())
        .parse::<u16>()
        .map_err(|_| messages.text("panelPort"))?;
    let tcp = TcpListener::bind((bind, port))
        .await
        .map_err(|_| messages.text("panelPort"))?;
    let port = tcp
        .local_addr()
        .map_err(|_| messages.text("panelPort"))?
        .port();
    let public = public::Public::new(port, env::var("CV_PANEL_URL").ok().as_deref())
        .ok_or(messages.text("panelUrl"))?;
    let data = env::var_os("CV_WORLD_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .or_else(|| env::var_os("USERPROFILE"))
                .map(|home| PathBuf::from(home).join(".local/share/craftverse/server"))
        })
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or(messages.text("panelStorage"))?;
    let root = env::var_os("CV_ADMIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| data.join(".cv-admin"));
    let fail = messages.text("panelStorage");
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&data).map_err(|_| fail)?;
    builder.create(&root).map_err(|_| fail)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(&root).map_err(|_| fail)?.permissions().mode() & 0o077 != 0 {
            if env::var_os("CV_ADMIN_DIR").is_some() {
                return Err(fail.into());
            }
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).map_err(|_| fail)?;
        }
    }
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("admin.lock"))
        .map_err(|_| fail)?;
    lock.try_lock().map_err(|_| fail)?;
    let admin = Administrator::open(&root).ok_or(fail)?;
    let (auth, initial) = Auth::open(&root).ok_or(fail)?;
    let game = Game::new(library, seed, pin, address, data).ok_or(messages.text("world"))?;
    let shared = Arc::new(Panel {
        _lock: lock,
        root,
        changes: game.console.changes.clone(),
        game: Mutex::new(game),
        public,
        cookie: format!("cv_admin_{port}="),
        auth: Arc::new(Mutex::new(auth)),
        administrator: Mutex::new(admin),
        audit_pending: AtomicBool::new(false),
        audit_warning: messages.text("auditPending").into(),
        credentials: tokio::sync::Mutex::new(()),
        downloads: tokio::sync::Semaphore::new(2),
    });
    let weak = Arc::downgrade(&shared);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let Some(panel) = weak.upgrade() else { return };
            if let Ok(game) = panel.game.lock()
                && game.running.is_some()
                && game.save(true).is_err()
            {
                game.console.record("saveFailed", "");
            }
        }
    });
    let app = Router::new()
        .route("/api/events", get(events::serve))
        .route("/api/{action}", post(api))
        .route("/mcp", post(mcp::serve))
        .route("/", get(index))
        .route("/{name}", get(asset))
        .layer(DefaultBodyLimit::max(16384));
    let prefix = &shared.public.prefix;
    let app = if prefix.is_empty() {
        app
    } else {
        let base = shared.public.base.clone();
        Router::new()
            .route(
                prefix,
                get(move || async move { axum::response::Redirect::permanent(&base) }),
            )
            .nest(&format!("{prefix}/"), app)
    };
    let app = app
        .layer(middleware::from_fn_with_state(shared.clone(), guard))
        .with_state(shared.clone());
    tokio::spawn(async move {
        let _ = axum::serve(tcp, app).await;
    });
    Ok((shared, initial))
}
pub fn announce(messages: &Messages, panel: &Panel, initial: Option<String>) {
    println!("{}", messages.with_value("panel", &panel.public.base));
    if let Some(password) = initial {
        println!("{}", messages.with_value("temporary", &password));
    }
}
async fn index() -> Response {
    asset(Route("index.html".into())).await
}
async fn asset(Route(name): Route<String>) -> Response {
    ASSETS
        .iter()
        .find(|(file, _, _)| *file == name)
        .map(|(_, mime, data)| ([(h::CONTENT_TYPE, *mime)], *data).into_response())
        .unwrap_or_else(|| Status::NOT_FOUND.into_response())
}
fn header(headers: &HeaderMap, key: h::HeaderName) -> &str {
    headers
        .get(key)
        .and_then(|s| s.to_str().ok())
        .unwrap_or_default()
}
async fn guard(State(p): State<Shared>, req: Request<Body>, next: Next) -> Response {
    let headers = req.headers();
    let browser = req
        .uri()
        .path()
        .starts_with(&format!("{}/api/", p.public.prefix));
    // Same-origin EventSource GETs can omit Origin. Only accept that case
    // with browser-provided same-origin fetch metadata on this read-only route.
    let local_stream = req.method() == axum::http::Method::GET
        && req.uri().path() == format!("{}/api/events", p.public.prefix)
        && header(headers, h::HeaderName::from_static("sec-fetch-site")) == "same-origin";
    if !p.public.trusted(headers, browser && !local_stream) {
        return error("denied");
    }
    let mut response = next.run(req).await;
    let headers = response.headers_mut();
    headers.insert(h::CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(h::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    headers.insert(h::REFERRER_POLICY, "same-origin".parse().unwrap());
    headers.insert(h::CONTENT_SECURITY_POLICY,"default-src 'self'; connect-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'".parse().unwrap());
    response
}
enum Output {
    Data(Value),
    File(Vec<u8>),
}
fn public_code(code: &str) -> &str {
    match code {
        "member" | "offline" => "missing",
        "unavailable" => "failed",
        other => other,
    }
}
fn error(code: &str) -> Response {
    let code = public_code(code);
    let status = match code {
        "auth" => Status::UNAUTHORIZED,
        "denied" => Status::FORBIDDEN,
        "limited" => Status::TOO_MANY_REQUESTS,
        "busy" => Status::CONFLICT,
        "failed" | "storage" => Status::INTERNAL_SERVER_ERROR,
        _ => Status::BAD_REQUEST,
    };
    (status, Json(json!({"error":code}))).into_response()
}
async fn api(
    State(p): State<Shared>,
    Route(action): Route<String>,
    req: Request<Body>,
) -> Response {
    let (parts, body) = req.into_parts();
    let session = p.session_key(&parts.headers);
    if header(&parts.headers, h::CONTENT_TYPE).split(';').next() != Some("application/json") {
        return error("invalid");
    }
    // Authenticate large uploads before allocating a body, then recheck the
    // session in web() in case it expired while the data was arriving.
    let max = match action.as_str() {
        "install" | "update" | "import" | "edit" => {
            match p.auth.try_lock() {
                Ok(auth) => match auth.state(session) {
                    "ready" => (),
                    "change" => return error("denied"),
                    _ => return error("auth"),
                },
                Err(_) => return error("busy"),
            }
            match action.as_str() {
                "install" | "update" => 16 * 1024 * 1024,
                "edit" => 128 * 1024,
                _ => 86 * 1024 * 1024,
            }
        }
        _ => 16384,
    };
    let Ok(bytes) = axum::body::to_bytes(body, max).await else {
        return error("limited");
    };
    let Ok(args) = serde_json::from_slice(&bytes) else {
        return error("invalid");
    };
    drop(bytes);
    p.web(session, &action, args).await.unwrap_or_else(error)
}
impl Panel {
    fn session_key<'a>(&self, headers: &'a HeaderMap) -> &'a str {
        header(headers, h::COOKIE)
            .split(';')
            .find_map(|s| s.trim().strip_prefix(&self.cookie))
            .unwrap_or_default()
    }
    async fn web(&self, session: &str, action: &str, args: Value) -> Result<Response> {
        if !args.is_object() {
            return Err("invalid");
        }
        if matches!(action, "login" | "password") {
            let _guard = self.credentials.try_lock().map_err(|_| "busy")?;
            let auth = self.auth.clone();
            let change = action == "password";
            let old = session.to_owned();
            let (key, state) = tokio::task::spawn_blocking(move || {
                let mut auth = auth.lock().map_err(|_| "failed")?;
                let password = args["password"].as_str().ok_or("invalid")?;
                let key = if change {
                    auth.change(&old, args["current"].as_str().unwrap_or_default(), password)?
                } else {
                    auth.login(password)?
                };
                let state = auth.state(&key);
                Ok::<_, &'static str>((key, state))
            })
            .await
            .map_err(|_| "failed")??;
            if change {
                self.audit("web", "password", None)
            }
            return Ok(self.session(&key, state));
        }
        let state = self.auth.try_lock().map_err(|_| "busy")?.state(session);
        match action {
            "session" => return Ok(Json(json!({"state":state})).into_response()),
            "logout" => {
                self.auth.try_lock().map_err(|_| "busy")?.logout(session);
                self.changes.send_replace(());
                return Ok(self.session("", "guest"));
            }
            _ => (),
        }
        if state != "ready" {
            return Err(if state == "change" { "denied" } else { "auth" });
        }
        if matches!(action, "githubPackage" | "githubVersions") {
            // Do not hold a world or credentials lock during network I/O.
            let _permit = self.downloads.try_acquire().map_err(|_| "busy")?;
            use packs::github::Reply;
            let reply = packs::github::download(
                args["github"].as_str().ok_or("github")?,
                action == "githubVersions",
                args["current"].as_str(),
            )
            .await?;
            if self.auth.try_lock().map_err(|_| "busy")?.state(session) != "ready" {
                return Err("auth");
            }
            let (name, bytes) = match reply {
                Reply::Versions(versions) => return Ok(Json(versions).into_response()),
                Reply::Current => return Ok(Status::NO_CONTENT.into_response()),
                Reply::File { name, bytes } => (name, bytes),
            };
            let filename = url::form_urlencoded::byte_serialize(name.as_bytes())
                .collect::<String>()
                .replace('+', "%20");
            let disposition = format!("attachment; filename*=UTF-8''{filename}");
            return Ok((
                [
                    (h::CONTENT_TYPE, "application/octet-stream"),
                    (h::CONTENT_DISPOSITION, disposition.as_str()),
                ],
                bytes,
            )
                .into_response());
        }
        if action == "token" {
            let enabled = args["enabled"].as_bool().ok_or("invalid")?;
            let token = self.auth.try_lock().map_err(|_| "busy")?.token(enabled)?;
            self.audit("web", action, None);
            return Ok(Json(json!({"token":token})).into_response());
        }
        Ok(match self.execute("web", action, &args)? {
            Output::Data(data) => Json(data).into_response(),
            Output::File(bytes) => (
                [
                    (h::CONTENT_TYPE, "application/octet-stream"),
                    (h::CONTENT_DISPOSITION, "attachment; filename=world.cvworld"),
                ],
                bytes,
            )
                .into_response(),
        })
    }
    fn session(&self, key: &str, state: &str) -> Response {
        let cookie = format!(
            "{}{key}; HttpOnly; SameSite=Strict; Path={}/api/{}{}",
            self.cookie,
            self.public.prefix,
            if self.public.secure { "; Secure" } else { "" },
            if key.is_empty() { "; Max-Age=0" } else { "" }
        );
        ([(h::SET_COOKIE, cookie)], Json(json!({"state":state}))).into_response()
    }
}

pub async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! { _=term.recv()=>(), _=tokio::signal::ctrl_c()=>() }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}
