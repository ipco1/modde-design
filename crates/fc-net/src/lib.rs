//! HTTP fetches for Frankencanvas (link previews, web embeds, audio streams), used by fc-app and fc-mcp.
//!
//! [`fetch`] is the one way out to the network. It is safe to call with any URL a user or an agent typed:
//! - Only `http` and `https`.
//! - **No requests to the local machine or the local network (SSRF).** Every connection, including each redirect,
//!   resolves its host through [`PublicOnly`], which refuses loopback, private, link-local, shared, multicast,
//!   documentation and other non-public addresses, also when they hide inside an IPv6 address. The check happens
//!   on the addresses the connection then uses, so a DNS answer can't change between the check and the connect.
//!   Proxies from the environment are ignored for the same reason.
//! - Time, size and redirects are capped by [`Limits`].
//!
//! `fetch` blocks until the response is read. Call it from a worker thread, never from the UI thread.
//!
//! On top of it: [`page`] reads what a web page says about itself, [`tiles`] makes a picture of a map, and
//! [`cards`] fills in link, map and image cards with them (shared by the app and the MCP server). [`image_bank`]
//! searches free images on Openverse (DR15.4).

pub mod cards;
pub mod image_bank;
#[cfg(unix)]
pub mod link_socket;
pub mod page;
pub mod tiles;
pub mod web_import;
#[cfg(windows)]
pub mod local_pipe;

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;
use ureq::ResponseExt;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// Whole-request time limit by default: connect, redirects and body.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// Body size limit by default. A web page's head (title, preview image link) fits well within it.
pub const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Redirects followed by default.
pub const DEFAULT_MAX_REDIRECTS: u32 = 5;

/// How far one fetch may go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// For the whole request, redirects and body included.
    pub timeout: Duration,
    /// Largest body read; a larger one is an error.
    pub max_bytes: u64,
    pub max_redirects: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { timeout: DEFAULT_TIMEOUT, max_bytes: DEFAULT_MAX_BYTES, max_redirects: DEFAULT_MAX_REDIRECTS }
    }
}

/// A successful response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// The URL after redirects.
    pub url: String,
    pub status: u16,
    /// The `Content-Type` header, as sent.
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// Why a fetch failed. The `Display` text is written for the user or the agent that asked.
#[derive(Debug)]
pub enum FetchError {
    /// Not an `http` or `https` URL.
    BadUrl(String),
    /// The host is on this computer or the local network (or another non-public address).
    BlockedAddress(String),
    /// The server answered with an error status.
    Status(u16),
    TooLarge { max_bytes: u64 },
    TooManyRedirects,
    Timeout,
    /// Anything else on the way: DNS, TLS, a broken connection.
    Network(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::BadUrl(url) => write!(f, "`{url}` is not an http or https URL"),
            FetchError::BlockedAddress(host) => {
                write!(f, "{host} is on this computer or the local network; only public web addresses are fetched")
            }
            FetchError::Status(status) => write!(f, "the server answered {status}"),
            FetchError::TooLarge { max_bytes } => write!(f, "the response is larger than {max_bytes} bytes"),
            FetchError::TooManyRedirects => f.write_str("too many redirects"),
            FetchError::Timeout => f.write_str("the server took too long to answer"),
            FetchError::Network(reason) => write!(f, "network error: {reason}"),
        }
    }
}

impl std::error::Error for FetchError {}

impl FetchError {
    /// Whether the request never got an answer: the connection failed or the server didn't speak in time. A server
    /// that answered with an error status, a refused address or a body that was too large did answer, so the network
    /// works. A few sites failing this way says little; many do say the computer is offline.
    pub fn is_unreachable(&self) -> bool {
        matches!(self, FetchError::Network(_) | FetchError::Timeout)
    }
}

/// GETs `url` within `limits`, refusing non-public addresses at every hop (see the module docs). A body larger
/// than `limits.max_bytes` is an error.
pub fn fetch(url: &str, limits: Limits) -> Result<Fetched, FetchError> {
    fetch_as(url, limits, USER_AGENT)
}

/// [`fetch`], sent with `user_agent` instead of [`USER_AGENT`]. For servers that choose what to answer by the
/// browser asking, such as Google Fonts, which sends TrueType files only to browsers too old for WOFF.
pub fn fetch_as(url: &str, limits: Limits, user_agent: &str) -> Result<Fetched, FetchError> {
    let (mut response, head) = get(url, limits, user_agent)?;
    let body = response.body_mut().with_config().limit(limits.max_bytes).read_to_vec().map_err(fetch_error)?;
    Ok(head.with_body(body))
}

/// Like [`fetch`], but reads only the first `limits.max_bytes` of the body and drops the rest without an error.
/// For web pages, whose `<head>` (title, preview image) comes first however long the page is.
pub fn fetch_start(url: &str, limits: Limits) -> Result<Fetched, FetchError> {
    use std::io::Read;
    let (mut response, head) = get(url, limits, USER_AGENT)?;
    let mut body = Vec::new();
    let reader = response.body_mut().as_reader();
    reader.take(limits.max_bytes).read_to_end(&mut body).map_err(|error| FetchError::Network(error.to_string()))?;
    Ok(head.with_body(body))
}

/// The URL `url` ends at after its redirects, without reading the body: how a short link (`maps.app.goo.gl/…`)
/// is expanded.
pub fn resolve(url: &str, limits: Limits) -> Result<String, FetchError> {
    let (_response, head) = get(url, limits, USER_AGENT)?;
    Ok(head.url)
}

/// The response's status line and headers, before its body is read.
struct Head {
    url: String,
    status: u16,
    content_type: Option<String>,
}

impl Head {
    fn with_body(self, body: Vec<u8>) -> Fetched {
        Fetched { url: self.url, status: self.status, content_type: self.content_type, body }
    }
}

fn get(url: &str, limits: Limits, user_agent: &str) -> Result<(ureq::http::Response<ureq::Body>, Head), FetchError> {
    if !is_web_url(url) {
        return Err(FetchError::BadUrl(url.to_owned()));
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(limits.timeout))
        .max_redirects(limits.max_redirects)
        .proxy(None)
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), PublicOnly);
    let request = agent.get(url.trim()).header("User-Agent", user_agent).header("Accept-Language", "en,*;q=0.5");
    let response = request.call().map_err(fetch_error)?;
    let content_type = response.headers().get("content-type").and_then(|value| value.to_str().ok());
    let head = Head {
        url: response.get_uri().to_string(),
        status: response.status().as_u16(),
        content_type: content_type.map(str::to_owned),
    };
    Ok((response, head))
}

/// Sent with every request. Map tile servers ask apps to name themselves; some sites refuse library defaults.
pub const USER_AGENT: &str = concat!("Frankencanvas/", env!("CARGO_PKG_VERSION"), " (desktop mood board)");

/// An absolute `http` or `https` URL with a host.
fn is_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
}

fn fetch_error(error: ureq::Error) -> FetchError {
    match error {
        ureq::Error::StatusCode(status) => FetchError::Status(status),
        ureq::Error::BodyExceedsLimit(max_bytes) => FetchError::TooLarge { max_bytes },
        ureq::Error::TooManyRedirects => FetchError::TooManyRedirects,
        ureq::Error::Timeout(_) => FetchError::Timeout,
        ureq::Error::BadUri(uri) => FetchError::BadUrl(uri),
        ureq::Error::Io(io_error) => match blocked_host(&io_error) {
            Some(host) => FetchError::BlockedAddress(host),
            None => FetchError::Network(io_error.to_string()),
        },
        other => FetchError::Network(other.to_string()),
    }
}

/// The host [`PublicOnly`] refused, if that is what this I/O error is.
fn blocked_host(error: &io::Error) -> Option<String> {
    let blocked = error.get_ref()?.downcast_ref::<Blocked>()?;
    Some(blocked.host.clone())
}

/// The resolver's refusal, carried through ureq inside an `io::Error`.
#[derive(Debug)]
struct Blocked {
    host: String,
}

impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is not a public address", self.host)
    }
}

impl std::error::Error for Blocked {}

/// Resolves like the system does, then refuses the host if any of its addresses isn't public. Refusing the whole
/// host (not just dropping the bad addresses) keeps a name that points both inside and outside from being used.
#[derive(Debug)]
pub struct PublicOnly;

impl Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let addresses = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addresses.iter().all(|address: &SocketAddr| is_public(address.ip())) {
            return Ok(addresses);
        }
        let host = uri.host().unwrap_or_default().to_owned();
        Err(ureq::Error::Io(io::Error::new(io::ErrorKind::PermissionDenied, Blocked { host })))
    }
}

/// Whether `ip` is a public internet address: not this computer, the local network, link-local, shared (carrier
/// NAT), multicast, broadcast, documentation, benchmarking or reserved space. IPv6 addresses that embed an IPv4
/// address (mapped, NAT64, 6to4) are judged by that IPv4 address.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let is_shared = a == 100 && (64..128).contains(&b); // 100.64.0.0/10, carrier-grade NAT
    let is_protocol_assignment = a == 192 && b == 0 && c == 0; // 192.0.0.0/24
    let is_benchmarking = a == 198 && (b == 18 || b == 19); // 198.18.0.0/15
    let is_reserved = a >= 240; // 240.0.0.0/4 and broadcast
    let is_this_network = a == 0; // 0.0.0.0/8
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_documentation()
        || is_shared
        || is_protocol_assignment
        || is_benchmarking
        || is_reserved
        || is_this_network)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = embedded_v4(ip) {
        return is_public_v4(v4);
    }
    let first = ip.segments()[0];
    let is_unique_local = first & 0xFE00 == 0xFC00; // fc00::/7
    let is_link_local = first & 0xFFC0 == 0xFE80; // fe80::/10
    let is_site_local = first & 0xFFC0 == 0xFEC0; // fec0::/10, deprecated but still routed locally
    let is_documentation = first == 0x2001 && ip.segments()[1] == 0x0DB8; // 2001:db8::/32
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_unique_local
        || is_link_local
        || is_site_local
        || is_documentation)
}

/// The IPv4 address inside an IPv4-mapped (`::ffff:a.b.c.d`), NAT64 (`64:ff9b::a.b.c.d`) or 6to4
/// (`2002:aabb:ccdd::`) address.
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return Some(mapped);
    }
    let segments = ip.segments();
    let from_halves = |high: u16, low: u16| Ipv4Addr::from((u32::from(high) << 16) | u32::from(low));
    let is_nat64 = segments[..6] == [0x0064, 0xFF9B, 0, 0, 0, 0];
    if is_nat64 {
        return Some(from_halves(segments[6], segments[7]));
    }
    if segments[0] == 0x2002 {
        return Some(from_halves(segments[1], segments[2]));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn only_a_request_that_got_no_answer_says_the_network_is_down() {
        assert!(FetchError::Network("dns error".into()).is_unreachable());
        assert!(FetchError::Timeout.is_unreachable());
        assert!(!FetchError::Status(404).is_unreachable(), "a 404 is an answer");
        assert!(!FetchError::BlockedAddress("localhost".into()).is_unreachable(), "refused before connecting");
        assert!(!FetchError::BadUrl("x".into()).is_unreachable());
        assert!(!FetchError::TooLarge { max_bytes: 1 }.is_unreachable());
        assert!(!FetchError::TooManyRedirects.is_unreachable());
    }

    #[test]
    fn public_addresses_pass() {
        for address in ["93.184.216.34", "1.1.1.1", "2606:2800:220:1:248:1893:25c8:1946", "2002:5db8:d822::1"] {
            assert!(is_public(ip(address)), "{address}");
        }
    }

    #[test]
    fn local_and_private_addresses_are_refused() {
        let refused = [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "192.0.2.1",
            "::1",
            "::",
            "fd00::1",
            "fe80::1",
            "ff02::1",
            "2001:db8::1",
        ];
        for address in refused {
            assert!(!is_public(ip(address)), "{address}");
        }
    }

    #[test]
    fn ipv6_addresses_that_embed_a_local_ipv4_address_are_refused() {
        for address in ["::ffff:127.0.0.1", "::ffff:169.254.169.254", "64:ff9b::a00:1", "2002:7f00:1::"] {
            assert!(!is_public(ip(address)), "{address}");
        }
    }

    #[test]
    fn only_http_and_https_urls_are_fetched() {
        for url in ["file:///etc/passwd", "ftp://example.com", "javascript:alert(1)", "https://", "example.com"] {
            assert!(matches!(fetch(url, Limits::default()), Err(FetchError::BadUrl(_))), "{url}");
        }
    }

    #[test]
    fn a_url_on_this_computer_is_refused_before_any_connection() {
        let urls = ["http://127.0.0.1:9/", "http://localhost:9/", "http://[::1]:9/", "http://169.254.169.254/"];
        for url in urls {
            let error = fetch(url, Limits::default()).unwrap_err();
            assert!(matches!(error, FetchError::BlockedAddress(_)), "{url}: {error}");
        }
    }
}
