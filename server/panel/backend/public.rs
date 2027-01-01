//! One configured public origin. A client-supplied Forwarded header cannot change it.
use axum::http::{HeaderMap, header};
use url::Url;

pub struct Public {
    pub base: String,
    pub prefix: String,
    pub secure: bool,
    authority: String,
    alternate: Option<String>,
}
impl Public {
    pub fn new(port: u16, external: Option<&str>) -> Option<Self> {
        let fallback = format!("http://127.0.0.1:{port}/");
        let input = external.unwrap_or(&fallback);
        let url = Url::parse(input).ok()?;
        let secure = url.scheme() == "https";
        if !(secure
            || url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1")))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path().contains("//")
            || url.host_str().is_none()
            || !url
                .path()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_'))
        {
            return None;
        }
        let prefix = url.path().trim_end_matches('/').to_owned();
        let authority = url[url::Position::BeforeHost..url::Position::AfterPort].to_owned();
        let base = format!("{}{prefix}/", url.origin().ascii_serialization());
        Some(Self {
            authority,
            base,
            prefix,
            secure,
            alternate: external.is_none().then(|| format!("localhost:{port}")),
        })
    }
    pub fn trusted(&self, headers: &HeaderMap, browser: bool) -> bool {
        let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
            return false;
        };
        if host != self.authority && Some(host) != self.alternate.as_deref() {
            return false;
        }
        let mut origins = headers.get_all(header::ORIGIN).iter();
        let Some(origin) = origins.next() else {
            return !browser;
        };
        let scheme = if self.secure { "https" } else { "http" };
        origins.next().is_none() && origin == format!("{scheme}://{host}").as_str()
    }
}

#[test]
fn forwarding_is_not_authority() {
    assert!(Public::new(8081, Some("http://example.org/admin/")).is_none());
    assert!(Public::new(8081, Some("https://me@example.org")).is_none());
    let site = Public::new(8081, Some("https://example.org:8443/ops/cv")).unwrap();
    assert_eq!(site.base, "https://example.org:8443/ops/cv/");
    let mut headers = HeaderMap::new();
    headers.insert("host", "example.org:8443".parse().unwrap());
    headers.insert("x-forwarded-host", "arbitrary.invalid".parse().unwrap());
    assert!(!site.trusted(&headers, true));
    assert!(site.trusted(&headers, false));
    headers.insert("origin", "https://arbitrary.invalid".parse().unwrap());
    assert!(!site.trusted(&headers, false));
    headers.insert("origin", "https://example.org:8443".parse().unwrap());
    assert!(site.trusted(&headers, true));
    headers.insert("host", "127.0.0.1:8081".parse().unwrap());
    assert!(!site.trusted(&headers, true));
}
