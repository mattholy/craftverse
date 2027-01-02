//! Authenticated panel downloads only. The panel runs the same archive checks
//! as local import before submitting files to the authoritative package store.
use super::{INVALID, MAX_BYTES, Result, digest, github_source};
use reqwest::{Client, StatusCode, header, redirect};
use serde::Deserialize;
use std::time::Duration;

const SOURCE: &str = "github";
const NETWORK: &str = "githubNetwork";
const SIZE: &str = "packageSize";
const TIMEOUT: &str = "githubTimeout";

pub(in crate::panel) enum Reply {
    Versions(Vec<String>),
    Current,
    File { name: String, bytes: Vec<u8> },
}

pub(in crate::panel) async fn download(
    source: &str,
    list: bool,
    current: Option<&str>,
) -> Result<Reply> {
    let client = Client::builder()
        .user_agent(concat!("Craftverse-Server/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_proxy()
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| NETWORK)?;
    tokio::time::timeout(
        Duration::from_secs(90),
        resolve(source, list, current, |url, raw| read(&client, url, raw)),
    )
    .await
    .map_err(|_| TIMEOUT)?
}

fn network_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() { TIMEOUT } else { NETWORK }
}

// Every request stays on api.github.com. Never follow repository redirects.
async fn read(client: &Client, url: String, raw: bool) -> Result<Vec<u8>> {
    let accept = if raw {
        "application/vnd.github.raw+json"
    } else {
        "application/vnd.github+json"
    };
    let mut response = client
        .get(url)
        .header(header::ACCEPT, accept)
        .send()
        .await
        .map_err(network_error)?;
    match response.status() {
        StatusCode::OK => (),
        StatusCode::NOT_FOUND if raw => return Err(DIST),
        StatusCode::TOO_MANY_REQUESTS => return Err("githubLimited"),
        StatusCode::FORBIDDEN
            if response
                .headers()
                .get("x-ratelimit-remaining")
                .is_some_and(|v| v == "0")
                || response.headers().contains_key(header::RETRY_AFTER) =>
        {
            return Err("githubLimited");
        }
        status if status.is_server_error() => return Err(NETWORK),
        _ => return Err(SOURCE),
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BYTES as u64)
    {
        return Err(SIZE);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        if chunk.len() > MAX_BYTES - bytes.len() {
            return Err(SIZE);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

const DIST: &str = "githubDist";
const INTEGRITY: &str = "githubIntegrity";

fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut part = || {
        let n = parts.next()?;
        if n.len() > 9
            || (n.len() > 1 && n.starts_with('0'))
            || !n.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        n.parse().ok()
    };
    let result = [part()?, part()?, part()?];
    parts.next().is_none().then_some(result)
}
fn tag(s: &str) -> Option<&str> {
    s.strip_prefix('v').filter(|s| version(s).is_some())
}

pub(super) struct Target<'a> {
    base: String,
    pin: Option<&'a str>,
    name: Option<&'a str>,
}

pub(super) fn target(source: &str) -> Result<Target<'_>> {
    if !github_source(source, ".cvpack") {
        return Err(SOURCE);
    }
    let parts: Vec<_> = source.trim_end_matches('/').split('/').skip(3).collect();
    let [owner, repo, route @ ..] = parts.as_slice() else {
        return Err(SOURCE);
    };
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    if owner.contains('.') || repo.trim_matches('.').is_empty() {
        return Err(SOURCE);
    }
    let raw = source.starts_with("https://raw.githubusercontent.com/");
    let (mut pin, name) = match (raw, route) {
        (false, [] | ["tree", "dist"] | ["releases"] | ["releases", "latest"]) => (None, None),
        (false, ["releases", "tag", t]) => (Some(tag(t).ok_or(SOURCE)?), None),
        (false, ["releases", "download", t, file]) => (Some(tag(t).ok_or(SOURCE)?), Some(*file)),
        (false, ["releases", "latest", "download", file] | ["blob", "dist", file])
        | (true, ["dist", file]) => (None, Some(*file)),
        _ => return Err(SOURCE),
    };
    if let Some(file) = name {
        let (id, v) = file
            .strip_suffix(".cvpack")
            .and_then(|n| n.rsplit_once('-'))
            .ok_or(SOURCE)?;
        if !super::external::identifier(id) || version(v).is_none() || pin.is_some_and(|t| t != v) {
            return Err(SOURCE);
        }
        pin = Some(v);
    }
    Ok(Target {
        base: format!("{owner}/{repo}"),
        pin,
        name,
    })
}

pub(super) fn verify(url: &str, entry: &super::external::Entry) -> Result<()> {
    let source = target(url)?;
    let [a, b, c] = entry.version;
    let name = format!("{}-{a}.{b}.{c}.cvpack", entry.id);
    if source
        .pin
        .is_some_and(|v| version(v) != Some(entry.version))
        || source.name.is_some_and(|v| v != name)
    {
        return Err(INTEGRITY);
    }
    if let Some(repo) = entry.details["repo"].as_str()
        && let Ok(other) = target(repo)
        && !other.base.eq_ignore_ascii_case(&source.base)
    {
        return Err(INTEGRITY);
    }
    Ok(())
}

#[derive(Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}
impl Release {
    fn stable(&self) -> Option<&str> {
        if self.draft || self.prerelease {
            None
        } else {
            tag(&self.tag_name)
        }
    }
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Deserialize)]
struct Index {
    format: u8,
    id: String,
    versions: std::collections::BTreeMap<String, serde_json::Value>,
}
#[derive(Deserialize)]
struct Entry {
    file: String,
    size: u64,
    sha256: String,
}

async fn resolve<F: Future<Output = Result<Vec<u8>>>>(
    source: &str,
    list: bool,
    current: Option<&str>,
    get: impl Fn(String, bool) -> F,
) -> Result<Reply> {
    let target = target(source)?;
    let api = format!("https://api.github.com/repos/{}", target.base);
    let route = target
        .pin
        .map_or_else(|| "latest".into(), |v| format!("tags/v{v}"));
    let bytes = get(format!("{api}/releases/{route}"), false).await?;
    let info: Release = serde_json::from_slice(&bytes).map_err(|_| SOURCE)?;
    if list {
        let mut versions = Vec::new();
        if let Some(latest) = info.stable() {
            versions.push(latest.to_owned())
        }
        for page in 1..=10 {
            let bytes = get(format!("{api}/releases?per_page=100&page={page}"), false).await?;
            let releases: Vec<Release> = serde_json::from_slice(&bytes).map_err(|_| SOURCE)?;
            for release in &releases {
                if let Some(v) = release.stable()
                    && !versions.iter().any(|s| s == v)
                {
                    versions.push(v.to_owned())
                }
            }
            if releases.len() < 100 {
                break;
            }
        }
        if versions.is_empty() {
            return Err(SOURCE);
        }
        return Ok(Reply::Versions(versions));
    }
    let v = info.stable().ok_or(SOURCE)?;
    if target.pin.is_some_and(|pin| pin != v) {
        return Err(SOURCE);
    }
    if let Some(current) = current
        && version(current).ok_or(SOURCE)? >= version(v).ok_or(SOURCE)?
    {
        return Ok(Reply::Current);
    }
    let bytes = get(format!("{api}/contents/index.json?ref=dist"), true).await?;
    let mut index: Index = serde_json::from_slice(&bytes).map_err(|_| DIST)?;
    let entry: Entry =
        serde_json::from_value(index.versions.remove(v).ok_or(DIST)?).map_err(|_| DIST)?;
    let name = format!("{}-{v}.cvpack", index.id);
    if index.format != 1
        || !super::external::identifier(&index.id)
        || entry.file != name
        || target.name.is_some_and(|file| file != name)
        || entry.size == 0
        || entry.sha256.len() != 64
        || !entry
            .sha256
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(DIST);
    }
    if entry.size > MAX_BYTES as u64 {
        return Err(SIZE);
    }
    if let Some(asset) = info.assets.iter().find(|a| a.name == name)
        && (asset.size != entry.size
            || asset
                .digest
                .as_ref()
                .is_some_and(|s| s != &format!("sha256:{}", entry.sha256)))
    {
        return Err(INTEGRITY);
    }
    let bytes = get(format!("{api}/contents/{name}?ref=dist"), true).await?;
    if bytes.len() as u64 != entry.size || digest(&bytes) != entry.sha256 {
        return Err(INTEGRITY);
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(INVALID);
    }
    Ok(Reply::File { name, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::future::ready;

    const REPO: &str = "https://github.com/acme/maps";
    const API: &str = "https://api.github.com/repos/acme/maps";
    const BODY: &[u8] = b"PK\x03\x04sample";

    fn stable() -> serde_json::Value {
        json!({"tag_name":"v1.2.3","draft":false,"prerelease":false})
    }
    #[tokio::test]
    async fn versions_use_latest_first_then_stable_releases_only() {
        let result = resolve(REPO, true, None, |url, raw| {
            assert!(!raw);
            let docs = if url == format!("{API}/releases/latest") {
                stable()
            } else {
                assert_eq!(url, format!("{API}/releases?per_page=100&page=1"));
                json!([
                    {"tag_name":"v2.0.0","draft":false,"prerelease":true},
                    {"tag_name":"v3.0.0","draft":true,"prerelease":false},
                    {"tag_name":"v1.1.1","draft":false,"prerelease":false},
                    stable(), {"tag_name":"v1.01.7","draft":false,"prerelease":false}
                ])
            };
            ready(Ok(docs.to_string().into_bytes()))
        })
        .await
        .unwrap();
        let Reply::Versions(list) = result else {
            panic!()
        };
        assert_eq!(list, ["1.2.3", "1.1.1"]);
    }

    #[tokio::test]
    async fn updates_check_versions_before_reading_dist() {
        for version in ["1.2.3", "1.10.0"] {
            let reply = resolve(REPO, false, Some(version), |url, raw| {
                assert_eq!(url, format!("{API}/releases/latest"));
                assert!(!raw);
                ready(Ok(stable().to_string().into_bytes()))
            })
            .await
            .unwrap();
            assert!(matches!(reply, Reply::Current))
        }
    }

    #[tokio::test]
    async fn pins_exact_release_and_checks_dist_before_returning_bytes() {
        for (file, size, hash, error) in [
            ("maps-1.2.3.cvpack", BODY.len(), digest(BODY), None),
            ("maps-1.2.3.zip", BODY.len(), digest(BODY), Some(DIST)),
            ("../maps-1.2.3.cvpack", BODY.len(), digest(BODY), Some(DIST)),
            ("maps-1.2.3.cvpack", MAX_BYTES + 1, digest(BODY), Some(SIZE)),
            (
                "maps-1.2.3.cvpack",
                BODY.len(),
                "0".repeat(64),
                Some(INTEGRITY),
            ),
            ("maps-1.2.3.cvpack", 1, digest(BODY), Some(INTEGRITY)),
        ] {
            let reply=resolve(&format!("{REPO}/releases/tag/v1.2.3"),false,None,|url,raw|{
                if !raw{
                    assert_eq!(url,format!("{API}/releases/tags/v1.2.3"));
                    return ready(Ok(stable().to_string().into_bytes()))
                }
                if url==format!("{API}/contents/index.json?ref=dist"){
                    return ready(Ok(json!({"format":1,"id":"maps","versions":{"1.2.3":{"file":file,"size":size,"sha256":hash}}}).to_string().into_bytes()))
                }
                assert_eq!(url,format!("{API}/contents/maps-1.2.3.cvpack?ref=dist"));
                ready(Ok(BODY.to_vec()))
            }).await;
            match reply {
                Ok(Reply::File { name, bytes }) => {
                    assert_eq!(error, None);
                    assert_eq!(name, file);
                    assert_eq!(bytes, BODY)
                }
                Err(e) => assert_eq!(error, Some(e)),
                _ => panic!(),
            }
        }
    }
    #[test]
    fn refuse_unsafe_routes_and_tags() {
        for path in [
            "/tree/main",
            "/blob/main/maps-1.0.0.cvpack",
            "/blob/dist/maps-1.0.0.zip",
            "/blob/dist/../maps-1.0.0.cvpack",
            "/releases/tag/v1",
            "/releases/tag/v1.02.0",
            "/releases/tag/v1.2.3-beta",
            "/releases/download/v1.0.0/maps-2.0.0.cvpack",
            "?token=private",
        ] {
            assert!(target(&format!("{REPO}{path}")).is_err());
        }
    }
}
