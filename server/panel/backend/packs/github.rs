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

pub(in crate::panel) struct Package {
    pub name: String,
    pub bytes: Vec<u8>,
}

pub(in crate::panel) async fn download(source: &str) -> Result<Package> {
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
        resolve(source, |url, asset| read(&client, url, asset)),
    )
    .await
    .map_err(|_| TIMEOUT)?
}

fn network_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() { TIMEOUT } else { NETWORK }
}

// Only the release asset API may redirect. Never forward the signed URL,
// upstream headers or error bodies to the caller.
fn asset_location(location: &str) -> Result<url::Url> {
    let url = url::Url::parse(location).map_err(|_| SOURCE)?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
        )
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !url.path().starts_with("/github-production-release-asset/")
    {
        return Err(SOURCE);
    }
    Ok(url)
}

async fn read(client: &Client, url: String, asset: bool) -> Result<Vec<u8>> {
    let mut request = client.get(url);
    if asset {
        request = request.header(header::ACCEPT, "application/octet-stream");
    }
    let mut response = request.send().await.map_err(network_error)?;
    if asset && response.status().is_redirection() {
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|h| h.to_str().ok())
            .ok_or(SOURCE)?;
        response = client
            .get(asset_location(location)?)
            .send()
            .await
            .map_err(network_error)?;
    }
    match response.status() {
        StatusCode::OK => (),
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

#[derive(Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Deserialize)]
struct Tree {
    truncated: bool,
    tree: Vec<Node>,
}
#[derive(Deserialize)]
struct Node {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    size: Option<u64>,
}

enum Target<'a> {
    Raw(String, Option<u64>),
    Release(String, Option<&'a str>),
}

async fn resolve<F: Future<Output = Result<Vec<u8>>>>(
    source: &str,
    get: impl Fn(String, bool) -> F,
) -> Result<Package> {
    if !github_source(source, ".cvpack") {
        return Err(SOURCE);
    }
    let source = source.trim_end_matches('/');
    let parts: Vec<_> = source.split('/').skip(3).collect();
    let [owner, repo, route @ ..] = parts.as_slice() else {
        return Err(SOURCE);
    };
    let api = format!("https://api.github.com/repos/{owner}/{repo}");
    let root = format!("https://raw.githubusercontent.com/{owner}/{repo}");
    let latest = || Target::Release("latest".into(), None);
    let target = match route {
        _ if source.starts_with("https://raw.githubusercontent.com/") => {
            Target::Raw(source.into(), None)
        }
        ["blob", path @ ..] => Target::Raw(format!("{root}/{}", path.join("/")), None),
        ["releases"] | ["releases", "latest"] => latest(),
        ["releases", "tag", tag] => Target::Release(format!("tags/{tag}"), None),
        ["releases", "download", tag, name] => Target::Release(format!("tags/{tag}"), Some(name)),
        ["releases", "latest", "download", name] => Target::Release("latest".into(), Some(name)),
        _ => {
            let (branch, prefix) = match route {
                [] => ("HEAD", String::new()),
                ["tree", branch] => (*branch, String::new()),
                ["tree", branch, path @ ..] => (*branch, format!("{}/", path.join("/"))),
                _ => return Err(SOURCE),
            };
            let bytes = get(format!("{api}/git/trees/{branch}?recursive=1"), false).await?;
            let tree: Tree = serde_json::from_slice(&bytes).map_err(|_| SOURCE)?;
            if tree.truncated {
                return Err(SOURCE);
            }
            let mut candidates = tree.tree.into_iter().filter(|n| {
                n.kind == "blob" && n.path.starts_with(&prefix) && n.path.ends_with(".cvpack")
            });
            match candidates.next() {
                Some(node) if candidates.next().is_none() => {
                    Target::Raw(format!("{root}/{branch}/{}", node.path), node.size)
                }
                None if route.is_empty() => latest(),
                _ => return Err(SOURCE),
            }
        }
    };
    let (url, name, size, sha, asset) = match target {
        Target::Raw(url, size) => {
            if !github_source(&url, ".cvpack") {
                return Err(SOURCE);
            }
            let name = url.rsplit('/').next().ok_or(SOURCE)?.to_owned();
            (url, name, size, None, false)
        }
        Target::Release(route, name) => {
            let bytes = get(format!("{api}/releases/{route}"), false).await?;
            let info: Release = serde_json::from_slice(&bytes).map_err(|_| SOURCE)?;
            if info.draft || (route == "latest" && info.prerelease) {
                return Err(SOURCE);
            }
            let mut matches = info
                .assets
                .into_iter()
                .filter(|a| a.name.ends_with(".cvpack") && name.is_none_or(|n| n == a.name));
            let asset = matches.next().ok_or(SOURCE)?;
            if matches.next().is_some() {
                return Err(SOURCE);
            }
            (
                format!("{api}/releases/assets/{}", asset.id),
                asset.name,
                Some(asset.size),
                asset.digest,
                true,
            )
        }
    };
    if name.len() > 255 || name.contains(['/', '\\']) || name.chars().any(char::is_control) {
        return Err(SOURCE);
    }
    if size.is_some_and(|n| n > MAX_BYTES as u64) {
        return Err(SIZE);
    }
    let bytes = get(url, asset).await?;
    if size.is_some_and(|n| n != bytes.len() as u64)
        || sha.is_some_and(|s| s != format!("sha256:{}", digest(&bytes)))
    {
        return Err("githubIntegrity");
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(INVALID);
    }
    Ok(Package { name, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::future::ready;

    const REPO: &str = "https://github.com/acme/maps";
    const API: &str = "https://api.github.com/repos/acme/maps/";
    const RAW: &str = "https://raw.githubusercontent.com/acme/maps/main/data/map.cvpack";
    // Only the downloader is under test here. The panel suite checks full archives.
    const BODY: &[u8] = b"PK\x03\x04sample";

    #[tokio::test]
    async fn selects_only_cvpack_and_respects_explicit_tags() {
        for (path, tag) in [
            ("", "latest"),
            ("/releases/latest/download/map.cvpack", "latest"),
            ("/releases/tag/v1", "tags/v1"),
            ("/releases/download/v1/map.cvpack", "tags/v1"),
        ] {
            let package = resolve(&format!("{REPO}{path}"), |url, asset| {
                let bytes = if url == format!("{API}git/trees/HEAD?recursive=1") {
                    assert!(path.is_empty() && !asset);
                    json!({"truncated":false,"tree":[{"type":"blob","path":"map.zip"}]}).to_string().into_bytes()
                } else if asset {
                    assert_eq!(url, format!("{API}releases/assets/12"));
                    BODY.to_vec()
                } else {
                    assert_eq!(url, format!("{API}releases/{tag}"));
                    json!({"draft":false,"prerelease":false,"assets":[
                        {"id":11,"name":"map.zip","size":12},
                        {"id":12,"name":"map.cvpack","size":BODY.len(),"digest":format!("sha256:{}",digest(BODY))}
                    ]}).to_string().into_bytes()
                };
                ready(Ok(bytes))
            }).await.unwrap();
            assert_eq!(package.bytes, BODY);
            assert_eq!(package.name, "map.cvpack");
        }
    }

    #[tokio::test]
    async fn directory_blob_and_raw_use_only_selected_package() {
        for source in [
            RAW,
            &format!("{REPO}/blob/main/data/map.cvpack"),
            &format!("{REPO}/tree/main/data"),
        ] {
            let package = resolve(source, |url, asset| {
                assert!(!asset);
                if url == RAW {
                    return ready(Ok(BODY.to_vec()));
                }
                assert_eq!(url, format!("{API}git/trees/main?recursive=1"));
                ready(Ok(json!({"truncated":false,"tree":[
                    {"type":"blob","path":"data/map.zip"},
                    {"type":"blob","path":"database/other.cvpack"},
                    {"type":"blob","path":"data/map.cvpack","size":BODY.len()}
                ]})
                .to_string()
                .into_bytes()))
            })
            .await
            .unwrap();
            assert_eq!(package.name, "map.cvpack");
            assert_eq!(package.bytes, BODY);
        }
    }

    #[tokio::test]
    async fn reject_bad_sources_before_network_and_untrusted_redirects() {
        for url in [
            "https://github.com/acme/maps/releases/download/v1/map.zip",
            "https://github.com/acme/maps/releases/latest/download/map.zip",
            "https://github.com/acme/maps/blob/main/map.zip",
            "https://raw.githubusercontent.com/acme/maps/main/map.zip",
            "https://github.com/acme/maps/blob/main/../map.cvpack",
            "https://github.com/acme/maps?token=private",
            "https://localhost/acme/maps",
        ] {
            assert_eq!(
                resolve(url, |_, _| async { panic!("unexpected request") })
                    .await
                    .err(),
                Some(SOURCE)
            );
        }
        let path = "/github-production-release-asset/12/abcd?sig=value";
        assert!(
            asset_location(&format!(
                "https://release-assets.githubusercontent.com{path}"
            ))
            .is_ok()
        );
        for origin in [
            "http://objects.githubusercontent.com",
            "https://localhost",
            "https://release-assets.githubusercontent.com.invalid",
            "https://user@objects.githubusercontent.com",
            "https://objects.githubusercontent.com:1234",
        ] {
            assert!(asset_location(&format!("{origin}{path}")).is_err());
        }
    }

    #[tokio::test]
    async fn refuse_ambiguous_corrupt_or_oversized_releases() {
        let file = json!({"id":1,"name":"map.cvpack","size":BODY.len()});
        for (assets, error) in [
            (json!([{"id":1,"name":"map.zip","size":BODY.len()}]), SOURCE),
            (json!([file, file]), SOURCE),
            (
                json!([{"id":1,"name":"map.cvpack","size":MAX_BYTES+1}]),
                SIZE,
            ),
            (
                json!([{"id":1,"name":"map.cvpack","size":1}]),
                "githubIntegrity",
            ),
            (
                json!([{"id":1,"name":"map.cvpack","size":BODY.len(),"digest":"sha256:wrong"}]),
                "githubIntegrity",
            ),
        ] {
            let result = resolve(&format!("{REPO}/releases/latest"), |_, asset| {
                if asset {
                    assert_eq!(error, "githubIntegrity");
                    return ready(Ok(BODY.to_vec()));
                }
                ready(Ok(
                    json!({"draft":false,"prerelease":false,"assets":assets})
                        .to_string()
                        .into_bytes(),
                ))
            })
            .await;
            assert_eq!(result.err(), Some(error));
        }
    }
}
