//! Actor labels, HC target resolution, Egglog classification, filter matching, and machine requests.

/// Resolve the active caller actor label from `GET /v1/whoami` (never hardcodes a user).
#[must_use]
pub fn resolve_actor_label(
    whoami: Option<&kiln_fleet_core::wire_types::CallerWhoamiDto>,
) -> Option<String> {
    let w = whoami?;
    let principal = crate::core::schema::clean_inline_text(&w.principal);
    if !principal.is_empty() {
        return Some(principal);
    }
    if let Some(login) = w
        .user_login
        .as_deref()
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
    {
        return Some(login);
    }
    let machine = crate::core::schema::clean_inline_text(&w.machine);
    (!machine.is_empty()).then_some(machine)
}

/// Resolve the target address passed to `hc attach [--observe] --history 500 <addr>`:
/// 1. Explicit non-empty `meta.terminal_id` if present
/// 2. Bare `pane_id` if `local_hostname == Some(machine)`
/// 3. `"{machine}/{pane_id}"` otherwise
#[must_use]
pub fn resolve_hc_target_address(
    machine: &str,
    local_hostname: Option<&str>,
    pane_id: &str,
    terminal_id: Option<&str>,
) -> String {
    if let Some(tid) = terminal_id.map(str::trim).filter(|s| !s.is_empty()) {
        return tid.to_owned();
    }
    let m = machine.trim();
    let p = pane_id.trim();
    if let Some(local) = local_hostname.map(str::trim).filter(|s| !s.is_empty())
        && (local == m || local.split('.').next() == m.split('.').next())
    {
        return p.to_owned();
    }
    if m.is_empty() {
        p.to_owned()
    } else {
        format!("{m}/{p}")
    }
}

/// Classify an Egglog verification receipt or error text into a semantic [`kiln_ui_core::identity::SignalTone`] and badge label.
#[must_use]
pub fn classify_egglog_output(output: &str) -> (kiln_ui_core::identity::SignalTone, &'static str) {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(output) {
        let verdict = val
            .pointer("/receipt/verdict")
            .or_else(|| val.get("verdict"))
            .and_then(serde_json::Value::as_str);
        if let Some(v) = verdict {
            if v.eq_ignore_ascii_case("verified") {
                return (kiln_ui_core::identity::SignalTone::Success, "VERIFIED");
            }
            if v.eq_ignore_ascii_case("counterexample") {
                return (
                    kiln_ui_core::identity::SignalTone::Warning,
                    "COUNTEREXAMPLE",
                );
            }
        }
        if val.get("error").is_some() {
            return (kiln_ui_core::identity::SignalTone::Danger, "ERROR");
        }
        return (kiln_ui_core::identity::SignalTone::Info, "RECEIPT");
    }
    (kiln_ui_core::identity::SignalTone::Danger, "ERROR")
}

#[must_use]
pub fn matches_filter(filter: &str, haystack: &str) -> bool {
    kiln_ui_core::fleet_snapshot::matches_filter(haystack, filter.trim())
}

pub(crate) fn extract_slot_totals(value: &serde_json::Value) -> Vec<(u64, u64)> {
    value
        .get("machines")
        .and_then(serde_json::Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter(|m| m.is_object())
                .map(|m| {
                    m.get("slots")
                        .and_then(serde_json::Value::as_object)
                        .map(|slots| {
                            slots.values().fold((0u64, 0u64), |(f, c), entry| {
                                let ef = entry
                                    .get("free")
                                    .and_then(serde_json::Value::as_u64)
                                    .unwrap_or(0);
                                let ec = entry
                                    .get("capacity")
                                    .and_then(serde_json::Value::as_u64)
                                    .unwrap_or(0);
                                (f.saturating_add(ef), c.saturating_add(ec))
                            })
                        })
                        .unwrap_or((0, 0))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn short_rev(rev: &str) -> String {
    rev.chars()
        .filter(|ch| !ch.is_control())
        .take(crate::core::schema::SHORT_REV_CHARS)
        .collect()
}

/// Returns `true` when `key` is a canonical wire [`FinalizerKey`](kiln-core) name.
#[must_use]
pub fn is_valid_finalizer_key(key: &str) -> bool {
    crate::core::VALID_FINALIZER_KEYS.contains(&key)
}

/// Validate and normalize an operator finalizer force-clear reason
/// (non-empty, single-line, no control chars, `<= MAX_FORCE_CLEAR_REASON_BYTES`).
pub fn normalize_force_clear_reason(raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err("force-clear reason must be single-line with no control characters".to_owned());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("force-clear reason must not be empty".to_owned());
    }
    if trimmed.len() > crate::core::MAX_FORCE_CLEAR_REASON_BYTES {
        return Err(format!(
            "force-clear reason exceeds {} bytes",
            crate::core::MAX_FORCE_CLEAR_REASON_BYTES
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate a finalizer, API token, or PR approval path identifier against
/// `kiln-fleet-core`'s exact grammar (`[A-Za-z0-9_-]{1,128}`).
#[must_use]
pub fn is_valid_finalizer_or_token_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= crate::core::MAX_FINALIZER_OR_TOKEN_ID_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
