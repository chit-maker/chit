//! Fetching `{image https://…}` over http(s).
//!
//! A small blocking client with a size limit and a time limit. Whether URLs
//! may be fetched at all is the caller's choice ([`Urls::allowed`]); the
//! library default is off, the CLI turns it on and `chit serve` and
//! `--safe` leave it off unless asked. When they're asked, only public
//! addresses are fetched ([`Urls::public_only`]).

#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
use std::net::IpAddr;
use std::time::Duration;

/// What the caller allows for URLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Urls {
    pub allowed: bool,
    /// Never fetch from a loopback, private or link-local address (the
    /// machine itself, its network, a cloud's metadata service): every
    /// address a name resolves to is checked, at each redirect, and only
    /// those checked are connected to.
    pub public_only: bool,
    /// The largest response body accepted, in bytes.
    pub max_bytes: u64,
    /// The whole fetch, redirects and body included, must finish in this.
    pub timeout: Duration,
}

impl Default for Urls {
    fn default() -> Self {
        Urls {
            allowed: false,
            public_only: false,
            max_bytes: 8 * 1024 * 1024,
            timeout: Duration::from_secs(10),
        }
    }
}

impl Urls {
    /// URLs allowed, with the default limits.
    pub fn on() -> Urls {
        Urls {
            allowed: true,
            ..Urls::default()
        }
    }
}

/// Why a fetch failed. Each kind has its own diagnostic code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    /// The caller turned URLs off.
    Disabled,
    /// The body was larger than the limit (bytes).
    #[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
    TooLarge(u64),
    /// It took longer than the limit.
    #[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
    Timeout(Duration),
    /// The host (as the URL or a redirect names it) is a loopback or
    /// private address, or resolves only to such, and the caller allows
    /// public ones only.
    #[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
    Private(String),
    /// Anything else: bad address, refused connection, HTTP error status.
    Failed(String),
}

/// Is `ip` an address on the public internet? Not the machine itself, a
/// private or shared network, link-local (where clouds keep their metadata
/// service), multicast, or reserved; an IPv4 address inside IPv6 is
/// judged as IPv4.
#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || a == 0
                // Shared address space (carrier-grade NAT), 100.64.0.0/10.
                || (a == 100 && (64..128).contains(&b))
                // Protocol assignments, 192.0.0.0/24.
                || (a == 192 && b == 0 && v4.octets()[2] == 0)
                // Benchmarking, 198.18.0.0/15.
                || (a == 198 && (18..20).contains(&b))
                // Reserved, 240.0.0.0/4.
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            // NAT64, 64:ff9b::/96: an IPv4 address in the last 32 bits.
            if s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0] {
                let [_, _, _, _, _, _, hi, lo] = s;
                let v4 = std::net::Ipv4Addr::from(((hi as u32) << 16) | lo as u32);
                return is_public(IpAddr::V4(v4));
            }
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                // IPv4-compatible (deprecated), ::/96.
                || s[..6] == [0, 0, 0, 0, 0, 0]
                // Unique local, fc00::/7.
                || (s[0] & 0xfe00) == 0xfc00
                // Link-local, fe80::/10.
                || (s[0] & 0xffc0) == 0xfe80
                // Documentation, 2001:db8::/32.
                || (s[0] == 0x2001 && s[1] == 0xdb8))
        }
    }
}

/// Is `src` a URL chit fetches (rather than a file name)?
pub fn is_url(src: &str) -> bool {
    src.starts_with("http://") || src.starts_with("https://")
}

/// Fetch `url`, within the caller's limits.
#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
pub fn fetch(url: &str, urls: &Urls) -> Result<Vec<u8>, FetchError> {
    fetch_checked(url, urls, is_public)
}

/// The name a [`Checked`] resolver's error gives, so it's known as its own.
#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
const NOT_PUBLIC: &str = "chit: not a public address: ";

/// Resolves a host as usual, then keeps only the addresses `ok` accepts,
/// failing if none are left. ureq connects only to the addresses its
/// resolver gives, and resolves again for each redirect, so what's checked
/// is what's connected to: a name can't resolve to one address when
/// checked and another when used.
#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
#[derive(Debug)]
struct Checked {
    ok: fn(IpAddr) -> bool,
}

#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
impl ureq::unversioned::resolver::Resolver for Checked {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        use ureq::unversioned::resolver::DefaultResolver;
        let all = DefaultResolver::default().resolve(uri, config, timeout)?;
        let mut kept = self.empty();
        for a in all.iter().filter(|a| (self.ok)(a.ip())) {
            kept.push(*a);
        }
        if kept.is_empty() {
            let host = uri.host().unwrap_or_default().to_owned();
            return Err(ureq::Error::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{NOT_PUBLIC}{host}"),
            )));
        }
        Ok(kept)
    }
}

/// [`fetch`], with `ok` saying which addresses are public (for tests,
/// which have only the loopback to work with).
#[cfg(all(feature = "urls", not(target_arch = "wasm32")))]
#[doc(hidden)]
pub fn fetch_checked(
    url: &str,
    urls: &Urls,
    ok: fn(IpAddr) -> bool,
) -> Result<Vec<u8>, FetchError> {
    if !urls.allowed {
        return Err(FetchError::Disabled);
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(urls.timeout))
        .max_redirects(5)
        .user_agent(concat!("chit/", env!("CARGO_PKG_VERSION")));
    let agent: ureq::Agent = if urls.public_only {
        // No proxy: the address checked must be the one connected to.
        ureq::Agent::with_parts(
            config.proxy(None).build(),
            ureq::unversioned::transport::DefaultConnector::default(),
            Checked { ok },
        )
    } else {
        config.build().into()
    };
    let map = |e: ureq::Error| match e {
        ureq::Error::Timeout(_) => FetchError::Timeout(urls.timeout),
        ureq::Error::BodyExceedsLimit(n) => FetchError::TooLarge(n),
        ureq::Error::StatusCode(c) => FetchError::Failed(format!("the server answered HTTP {c}")),
        ureq::Error::HostNotFound => FetchError::Failed("host not found".into()),
        ureq::Error::ConnectionFailed => FetchError::Failed("couldn't connect".into()),
        ureq::Error::Io(e) if e.to_string().starts_with(NOT_PUBLIC) => {
            FetchError::Private(e.to_string()[NOT_PUBLIC.len()..].to_owned())
        }
        ureq::Error::Io(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ) =>
        {
            FetchError::Timeout(urls.timeout)
        }
        e => FetchError::Failed(e.to_string()),
    };
    let mut resp = agent.get(url).call().map_err(map)?;
    // Refuse early when the server says it's too big.
    if let Some(n) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        if n > urls.max_bytes {
            return Err(FetchError::TooLarge(urls.max_bytes));
        }
    }
    resp.body_mut()
        .with_config()
        .limit(urls.max_bytes)
        .read_to_vec()
        .map_err(|e| match map(e) {
            FetchError::TooLarge(_) => FetchError::TooLarge(urls.max_bytes),
            other => other,
        })
}

/// Built without the `urls` feature, or for WebAssembly (which has no
/// sockets): every fetch fails.
#[cfg(not(all(feature = "urls", not(target_arch = "wasm32"))))]
pub fn fetch(_url: &str, urls: &Urls) -> Result<Vec<u8>, FetchError> {
    if !urls.allowed {
        return Err(FetchError::Disabled);
    }
    Err(FetchError::Failed(
        "this build of chit can't fetch URLs (built without the `urls` feature)".into(),
    ))
}
