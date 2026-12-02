//! Explicit serde default constructors and shared internal helpers for `core`.

pub(crate) const SHORT_REV_CHARS: usize = 8;

pub(crate) const fn bool_false() -> bool {
    false
}

pub(crate) const fn zero_u32() -> u32 {
    0
}

pub(crate) const fn zero_u64() -> u64 {
    0
}

pub(crate) const fn zero_usize() -> usize {
    0
}

pub(crate) const fn empty_string() -> String {
    String::new()
}

pub(crate) fn empty_vec<T>() -> Vec<T> {
    Vec::new()
}

pub(crate) fn empty_map<K, V>() -> std::collections::BTreeMap<K, V> {
    std::collections::BTreeMap::new()
}

pub(crate) const fn none_option<T>() -> Option<T> {
    None
}

pub(crate) const fn empty_work_queue_summary() -> crate::core::WorkQueueSummary {
    crate::core::WorkQueueSummary {
        ready_unclaimed: 0,
        total_ranked: 0,
        total_blocked: 0,
        truncated: false,
    }
}

pub(crate) fn clean_inline_text(raw: &str) -> String {
    raw.chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

pub(crate) fn clean_opt_string(raw: Option<String>) -> Option<String> {
    raw.map(|s| clean_inline_text(&s)).filter(|s| !s.is_empty())
}

pub(crate) fn validate_repo_slug(
    raw: &str,
) -> Result<kiln_fleet_core::wire_types::RepoSlug, String> {
    kiln_fleet_core::wire_types::RepoSlug::parse(raw.trim())
}

pub(crate) fn percent_encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
pub(crate) fn serialize_wire_request<T: serde::Serialize>(
    request: &T,
) -> Result<serde_json::Value, String> {
    serde_json::to_value(request).map_err(|err| format!("serialize wire request: {err}"))
}

pub(crate) fn format_halt_reason(reason: &serde_json::Value) -> String {
    if let Some(hosts) = reason
        .pointer("/degraded_hosts/hosts")
        .and_then(serde_json::Value::as_array)
    {
        let joined = hosts
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return format!("degraded hosts: {joined}");
    }
    if let Some(fdb) = reason.get("fdb_blocked") {
        let host = fdb
            .get("host")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("host");
        let budget = fdb
            .get("budget")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("budget");
        return format!("FDB blocked: {host} ({budget})");
    }
    if let Some(hosts) = reason
        .pointer("/concurrency_cap_reached/active_hosts")
        .and_then(serde_json::Value::as_array)
    {
        let joined = hosts
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return format!("concurrency cap: {joined}");
    }
    "rollout halted".to_owned()
}

pub(crate) fn parse_claim_row_from_value(
    value: &serde_json::Value,
    fallback_key: &str,
) -> Option<crate::core::ClaimRow> {
    if !value.is_object() {
        return None;
    }
    let identity = value
        .get("identity")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_key)
        .to_owned();
    if identity.is_empty() {
        return None;
    }
    let target = value
        .pointer("/scope/target/repository")
        .or_else(|| value.pointer("/scope/target/machine"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("scope");
    let scope = match value.pointer("/scope/path") {
        Some(serde_json::Value::String(s)) if s == "whole" => format!("{target} ."),
        Some(serde_json::Value::String(s)) if !s.is_empty() => format!("{target} {s}"),
        Some(serde_json::Value::Object(map)) => {
            match map.get("path").and_then(serde_json::Value::as_str) {
                Some(p) if !p.is_empty() => format!("{target} {p}"),
                _ => target.to_owned(),
            }
        }
        _ => target.to_owned(),
    };
    let tool = value
        .pointer("/holder/tool")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("agent");
    let host = value
        .pointer("/holder/host")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("host");
    let fence = value
        .get("fence")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let purpose = value
        .get("purpose")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let expires_ms = value.get("expires_ms").and_then(serde_json::Value::as_u64);
    let state = value
        .get("state")
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned);
    Some(crate::core::ClaimRow {
        identity,
        scope,
        holder: format!("{tool}@{host}"),
        fence,
        purpose,
        expires_ms,
        state,
    })
}

pub(crate) fn parse_claim_item_meta_from_value(
    item: &serde_json::Value,
) -> Option<crate::core::ClaimItemMeta> {
    if !item.is_object() {
        return None;
    }
    let expires_ms = item.get("expires_ms").and_then(serde_json::Value::as_u64);
    let session = item
        .pointer("/holder/session")
        .and_then(serde_json::Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    let tool = item
        .pointer("/holder/tool")
        .and_then(serde_json::Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    let host = item
        .pointer("/holder/host")
        .and_then(serde_json::Value::as_str)
        .map(clean_inline_text)
        .filter(|s| !s.is_empty());
    if expires_ms.is_none() && session.is_none() && tool.is_none() && host.is_none() {
        return None;
    }
    Some(crate::core::ClaimItemMeta {
        expires_ms,
        session,
        tool,
        host,
    })
}
