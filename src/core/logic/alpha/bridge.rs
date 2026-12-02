//! URL authority resolution, API prefix detection, and HTTP/transport error diagnostics.

fn url_host_authority(base_url: &str) -> &str {
    let trimmed = crate::core::normalize_base_url(base_url);
    let after_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(after_scheme);
    let without_userinfo = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if without_userinfo.starts_with('[') {
        without_userinfo
            .split_once(']')
            .and_then(|(inner, _)| without_userinfo.get(..inner.len().saturating_add(1)))
            .unwrap_or(without_userinfo)
    } else {
        without_userinfo
            .split_once(':')
            .map_or(without_userinfo, |(host, _)| host)
    }
}

/// Determine whether a base URL speaks direct `kiln-fleet` `/v1` or `kiln-web-service` `/api/fleet`.
///
/// Inspects only the URL host authority so loopback addresses (`127.0.0.1`, `localhost`, `[::1]`)
/// select `/v1` while remote hosts (including subdomains like `localhost.example.com` or query
/// strings mentioning `127.0.0.1`) select `/api/fleet`.
#[must_use]
pub fn api_prefix(base_url: &str) -> &'static str {
    let host = url_host_authority(base_url);
    if host.eq_ignore_ascii_case("127.0.0.1")
        || host.eq_ignore_ascii_case("localhost")
        || host.eq_ignore_ascii_case("[::1]")
    {
        "/v1"
    } else {
        "/api/fleet"
    }
}

/// Resolve the remote `/api/verify/egglog` URL for the currently selected endpoint.
/// Direct loopback `kiln-fleet` (`/v1`) does not serve `/api/verify/egglog`, so it
/// routes to [`crate::core::DEFAULT_REMOTE_URL`]; any web-service URL uses its own host.
#[must_use]
pub fn resolve_egglog_url(base_url: &str) -> String {
    let trimmed = crate::core::normalize_base_url(base_url);
    if api_prefix(trimmed) == "/api/fleet" && !trimmed.is_empty() {
        format!("{trimmed}/api/verify/egglog")
    } else {
        format!("{}/api/verify/egglog", crate::core::DEFAULT_REMOTE_URL)
    }
}

/// Extract a concise, control-char-sanitized operator error detail from a `kiln-fleet`
/// or `kiln-web-service` JSON error body (`{"error": "...", "code": "..."}` or
/// `{"message": "...", "code": "..."}`), falling back to bounded plain text.
#[must_use]
pub fn extract_server_error_detail(body: &str) -> Option<String> {
    const MAX_PLAIN_ERROR_CHARS: usize = 240;
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(body) {
        let msg = val
            .get("error")
            .or_else(|| val.get("message"))
            .and_then(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty());
        let code = val
            .get("code")
            .or_else(|| val.get("error_code"))
            .and_then(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty());
        match (msg, code) {
            (Some(m), Some(c)) if !m.eq_ignore_ascii_case(&c) => {
                return Some(format!("{m} [{c}]"));
            }
            (Some(m), _) => return Some(m),
            (None, Some(c)) => return Some(c),
            (None, None) => {}
        }
    }
    let cleaned = crate::core::schema::clean_inline_text(body);
    if cleaned.is_empty() {
        None
    } else {
        Some(super::portal::abbreviate_id(
            &cleaned,
            MAX_PLAIN_ERROR_CHARS,
        ))
    }
}

/// Format an HTTP non-2xx status error with server JSON diagnostic extraction and
/// actionable `401`/`403` authentication guidance.
#[must_use]
pub fn format_http_status_error(method: &str, url: &str, code: u16, body: &str) -> String {
    let detail = extract_server_error_detail(body);
    match code {
        401 => match detail {
            Some(d) => format!(
                "{method} {url} (HTTP 401): {d} — set KILN_FLEET_TOKEN for authenticated endpoints"
            ),
            None => format!(
                "{method} {url}: HTTP 401 Unauthorized — set KILN_FLEET_TOKEN for authenticated endpoints"
            ),
        },
        403 => match detail {
            Some(d) => format!(
                "{method} {url} (HTTP 403): {d} — caller role or KILN_FLEET_TOKEN lacks permission"
            ),
            None => format!(
                "{method} {url}: HTTP 403 Forbidden — caller role or KILN_FLEET_TOKEN lacks permission"
            ),
        },
        _ => match detail {
            Some(d) => format!("{method} {url} (HTTP {code}): {d}"),
            None => format!("{method} {url}: HTTP {code}"),
        },
    }
}

/// Format a concise, operator-actionable diagnostic message for HTTP/TLS transport errors,
/// turning opaque TLS `UnknownIssuer` / auth failures into clear guidance.
#[must_use]
pub fn format_transport_error_message(method: &str, url: &str, raw_err: &str) -> String {
    let lower = raw_err.to_ascii_lowercase();
    if lower.contains("unknownissuer")
        || lower.contains("unknown issuer")
        || lower.contains("invalidcertificate")
        || lower.contains("certificate")
        || lower.contains("handshake")
    {
        return format!(
            "{method} {url}: TLS certificate not trusted by default roots (local/tailnet CA). Use {} or {} ({raw_err})",
            crate::core::DEFAULT_REMOTE_URL,
            crate::core::DEFAULT_LOCAL_URL
        );
    }
    if lower.contains("status code 401") || lower.contains("http 401") {
        return format!(
            "{method} {url}: HTTP 401 Unauthorized — set KILN_FLEET_TOKEN for authenticated endpoints"
        );
    }
    if lower.contains("status code 403") || lower.contains("http 403") {
        return format!(
            "{method} {url}: HTTP 403 Forbidden — caller role or KILN_FLEET_TOKEN lacks permission"
        );
    }
    format!("{method} {url}: {raw_err}")
}
