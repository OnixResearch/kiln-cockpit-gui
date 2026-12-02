//! HTTP 409 Conflict classification into structured amber operator banners.

const HTTP_STATUS_CONFLICT: u16 = 409;
const DIGEST_ABBREV_CHARS: usize = 12;

/// Classification of HTTP `409 Conflict` responses from `kiln-fleet`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictKind {
    FleetCas,
    CairnCas,
    PaneControlLease,
    Other,
}

/// Structured amber UI banner rendered when a mutation hits HTTP `409 Conflict`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConflictBanner {
    pub kind: ConflictKind,
    pub title: String,
    pub detail: String,
    pub current_rv: Option<u64>,
    pub current_blake3: Option<String>,
    pub holder: Option<String>,
}

struct ConflictFields {
    code: Option<String>,
    current_rv: Option<u64>,
    current_blake3: Option<String>,
    holder: Option<String>,
    server_msg: Option<String>,
}

fn extract_conflict_fields(body: &str) -> ConflictFields {
    let parsed = serde_json::from_str::<serde_json::Value>(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|v| {
            v.get("code")
                .or_else(|| v.get("error_code"))
                .and_then(serde_json::Value::as_str)
        })
        .map(str::to_ascii_lowercase);
    let current_rv = parsed
        .as_ref()
        .and_then(|v| v.get("current_rv").and_then(serde_json::Value::as_u64));
    let current_blake3 = parsed
        .as_ref()
        .and_then(|v| v.get("current_blake3").and_then(serde_json::Value::as_str))
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty());
    let holder = parsed
        .as_ref()
        .and_then(|v| {
            v.get("holder")
                .or_else(|| v.get("controller"))
                .and_then(serde_json::Value::as_str)
        })
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty());
    let server_msg = parsed
        .as_ref()
        .and_then(|v| {
            v.get("message")
                .or_else(|| v.get("error"))
                .and_then(serde_json::Value::as_str)
        })
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty());
    ConflictFields {
        code,
        current_rv,
        current_blake3,
        holder,
        server_msg,
    }
}

fn build_fleet_cas_banner(fields: ConflictFields) -> ConflictBanner {
    let rv_hint = fields
        .current_rv
        .map_or_else(String::new, |rv| format!(" (server RV {rv})"));
    let detail = fields.server_msg.unwrap_or_else(|| {
        format!("Fleet state changed concurrently{rv_hint}. Click RELOAD LATEST before retrying.")
    });
    ConflictBanner {
        kind: ConflictKind::FleetCas,
        title: "CAS CONFLICT (409)".to_owned(),
        detail,
        current_rv: fields.current_rv,
        current_blake3: None,
        holder: None,
    }
}

fn build_cairn_cas_banner(fields: ConflictFields) -> ConflictBanner {
    let digest_hint = fields
        .current_blake3
        .as_deref()
        .map_or_else(String::new, |h| {
            format!(
                " (latest digest {})",
                crate::core::abbreviate_id(h, DIGEST_ABBREV_CHARS)
            )
        });
    let detail = fields.server_msg.unwrap_or_else(|| {
        format!(
            "Cairn artifact changed concurrently{digest_hint}. Click RELOAD LATEST before saving."
        )
    });
    ConflictBanner {
        kind: ConflictKind::CairnCas,
        title: "CAIRN CAS CONFLICT (409)".to_owned(),
        detail,
        current_rv: None,
        current_blake3: fields.current_blake3,
        holder: None,
    }
}

fn build_pane_lease_banner(fields: ConflictFields) -> ConflictBanner {
    let detail = match (&fields.server_msg, &fields.holder) {
        (Some(msg), _) => msg.clone(),
        (None, Some(h)) => format!(
            "Pane control is held by {}. Release or admin-takeover control before typing.",
            super::alpha::format_user_handle(h)
        ),
        (None, None) => {
            "Pane control lease conflict. Reload latest control state before retrying.".to_owned()
        }
    };
    ConflictBanner {
        kind: ConflictKind::PaneControlLease,
        title: "PANE LEASE CONFLICT (409)".to_owned(),
        detail,
        current_rv: None,
        current_blake3: None,
        holder: fields.holder,
    }
}

/// Classify an HTTP response status + body into a [`ConflictBanner`] when `status == 409`.
#[must_use]
pub fn classify_conflict_response(status: u16, body: &str) -> Option<ConflictBanner> {
    if status != HTTP_STATUS_CONFLICT {
        return None;
    }
    let fields = extract_conflict_fields(body);
    let lower_body = body.to_ascii_lowercase();
    if fields.code.as_deref() == Some("fleet_cas_conflict")
        || fields.current_rv.is_some()
        || lower_body.contains("fleet_cas_conflict")
    {
        return Some(build_fleet_cas_banner(fields));
    }
    if fields.code.as_deref() == Some("cairn_cas_conflict")
        || fields.current_blake3.is_some()
        || lower_body.contains("cairn_cas_conflict")
    {
        return Some(build_cairn_cas_banner(fields));
    }
    if fields.code.as_deref() == Some("pane_control_conflict")
        || fields.holder.is_some()
        || lower_body.contains("pane_control")
        || lower_body.contains("pane lease")
    {
        return Some(build_pane_lease_banner(fields));
    }
    let fallback_detail = fields.server_msg.unwrap_or_else(|| {
        let cleaned = crate::core::schema::clean_inline_text(body);
        if cleaned.is_empty() {
            "Concurrent modification detected (HTTP 409). Click RELOAD LATEST to sync.".to_owned()
        } else {
            cleaned
        }
    });
    Some(ConflictBanner {
        kind: ConflictKind::Other,
        title: "CONFLICT (409)".to_owned(),
        detail: fallback_detail,
        current_rv: fields.current_rv,
        current_blake3: fields.current_blake3,
        holder: fields.holder,
    })
}
