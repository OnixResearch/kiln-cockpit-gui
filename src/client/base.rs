//! Core HTTP agent pool, bearer auth, ETag cache, clock, and shared client types.

#[cfg(not(target_arch = "wasm32"))]
const HTTP_CONNECT_TIMEOUT_SECS: u64 = 4;
#[cfg(not(target_arch = "wasm32"))]
const SSE_READ_TIMEOUT_SECS: u64 = 20;
const TEST_FALLBACK_UNIX_MS: u64 = 1_700_000_000_000;
const MILLIS_PER_SECOND: u64 = 1_000;

pub(crate) struct FetchContext<'a> {
    pub(crate) base_url: &'a str,
    pub(crate) prefix: &'a str,
    pub(crate) now_ms: u64,
    pub(crate) connection: &'a str,
}

fn configured_bearer_token() -> Option<String> {
    crate::boot::current_env()
        .and_then(|env| env.kiln_fleet_token.as_deref())
        .and_then(crate::core::sanitize_bearer_token)
}

/// Returns `true` when a valid `KILN_FLEET_TOKEN` Bearer credential is configured.
#[must_use]
pub fn has_bearer_token() -> bool {
    configured_bearer_token().is_some()
}

/// Formatted `Authorization: Bearer <token>` header value when `KILN_FLEET_TOKEN` is set.
#[must_use]
pub fn auth_header_value() -> Option<String> {
    configured_bearer_token().map(|token| format!("Bearer {token}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn apply_auth(req: ureq::Request) -> ureq::Request {
    match auth_header_value() {
        Some(value) => req.set("Authorization", &value),
        None => req,
    }
}

pub(crate) fn etag_cache() -> &'static std::sync::Mutex<crate::core::EtagCache> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<crate::core::EtagCache>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(crate::core::EtagCache::new()))
}

/// Clear all cached HTTP `ETag`s (e.g. on endpoint switch or manual reload).
pub fn clear_etag_cache() {
    if let Ok(mut guard) = etag_cache().lock() {
        guard.clear();
    }
}

pub(crate) fn cached_etag_for(url: &str) -> Option<String> {
    etag_cache()
        .lock()
        .ok()
        .and_then(|guard| guard.get(url).map(ToOwned::to_owned))
}

pub(crate) fn store_etag_for(url: &str, etag: &str) {
    if let Ok(mut guard) = etag_cache().lock() {
        guard.record(url, etag);
    }
}

pub(crate) fn endpoint_url(base_url: &str, subpath: &str) -> String {
    let base = crate::core::normalize_base_url(base_url);
    let prefix = crate::core::api_prefix(base);
    format!("{base}{prefix}{subpath}")
}

/// Typed mutation error distinguishing HTTP `409 Conflict` from general failures.
#[derive(Clone, Debug)]
pub enum MutationError {
    Conflict(crate::core::ConflictBanner),
    Message(String),
}

impl MutationError {
    #[must_use]
    pub fn into_message(self) -> String {
        match self {
            Self::Conflict(banner) => format!("{}: {}", banner.title, banner.detail),
            Self::Message(msg) => msg,
        }
    }
}

impl From<String> for MutationError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

/// Persistent keep-alive HTTP/TLS connection pool (avoids per-poll TLS handshakes).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        let timeout = std::time::Duration::from_secs(HTTP_CONNECT_TIMEOUT_SECS);
        ureq::AgentBuilder::new()
            .timeout_connect(timeout)
            .timeout_read(timeout)
            .timeout_write(timeout)
            .build()
    })
}

/// Persistent SSE agent with longer read timeout.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sse_agent() -> &'static ureq::Agent {
    static SSE_AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    SSE_AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(HTTP_CONNECT_TIMEOUT_SECS))
            .timeout_read(std::time::Duration::from_secs(SSE_READ_TIMEOUT_SECS))
            .build()
    })
}

/// Current Unix epoch time in milliseconds via the startup-injected clock handle.
#[must_use]
pub fn unix_now_ms() -> u64 {
    let Some(now) = crate::boot::now_system_time() else {
        return TEST_FALLBACK_UNIX_MS;
    };
    let Ok(elapsed) = now.duration_since(web_time::UNIX_EPOCH) else {
        return 1;
    };
    elapsed
        .as_secs()
        .saturating_mul(MILLIS_PER_SECOND)
        .saturating_add(u64::from(elapsed.subsec_millis()))
        .max(1)
}

/// Auto-select local loopback `http://127.0.0.1:8095` if reachable, else `https://kiln.blr.dev`.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn resolve_default_url() -> String {
    let url = format!("{}/v1/health", crate::core::DEFAULT_LOCAL_URL);
    if apply_auth(agent().get(&url)).call().is_ok() {
        crate::core::DEFAULT_LOCAL_URL.to_owned()
    } else {
        crate::core::DEFAULT_REMOTE_URL.to_owned()
    }
}

/// Browser default coordinator URL from `window.location.origin`.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn resolve_default_url() -> String {
    web_sys::window()
        .and_then(|win| win.location().origin().ok())
        .map(|origin| origin.trim().trim_end_matches('/').to_owned())
        .filter(|origin| !origin.is_empty() && origin != "null")
        .unwrap_or_else(|| crate::core::DEFAULT_REMOTE_URL.to_owned())
}
