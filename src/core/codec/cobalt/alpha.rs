//! Claim scope enrichment, claim/work snapshot adapters, and work source parsing.

const MAX_CLAIM_SCOPE_ENTRIES: usize = 4_096;
const MAX_WORK_SOURCES: usize = 256;

fn extract_claim_scope_path(scope: &serde_json::Value) -> Option<String> {
    let path_val = scope.get("path")?;
    if let Some(s) = path_val.as_str() {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("whole") || trimmed.eq_ignore_ascii_case("whole_repo") {
            return Some(".".to_owned());
        }
        return (!trimmed.is_empty()).then(|| crate::core::schema::clean_inline_text(trimmed));
    }
    let obj = path_val.as_object()?;
    let inner = obj
        .get("path")
        .or_else(|| obj.get("unit"))
        .or_else(|| obj.get("subpath"))
        .and_then(serde_json::Value::as_str)?;
    let cleaned = crate::core::schema::clean_inline_text(inner);
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Enrich [`crate::core::ClaimRow::scope`] with `/scope/path/path` (or `.` for `"whole"`) when
/// `kiln-ui-core` only parsed the repository/machine target, ensuring same-repo path claims
/// remain distinct in Claims views and filters.
pub fn enrich_claim_scopes(claims: &mut [crate::core::ClaimRow], value: &serde_json::Value) {
    let raw_claims = value
        .get("claims")
        .and_then(serde_json::Value::as_array)
        .or_else(|| value.as_array());
    let Some(entries) = raw_claims else {
        return;
    };
    let mut path_by_id: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    for entry in entries {
        if path_by_id.len() >= MAX_CLAIM_SCOPE_ENTRIES {
            break;
        }
        let Some(id) = entry.get("identity").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(scope) = entry.get("scope") else {
            continue;
        };
        if let Some(path) = extract_claim_scope_path(scope) {
            path_by_id.insert(id.to_owned(), path);
        }
    }
    for claim in claims {
        if let Some(path) = path_by_id.get(&claim.identity)
            && !claim.scope.contains(' ')
        {
            claim.scope = format!("{} {path}", claim.scope);
        }
    }
}

#[must_use]
pub fn parse_claims_json(value: &serde_json::Value) -> Vec<crate::core::ClaimRow> {
    let mut claims = kiln_ui_core::fleet_snapshot::parse_claims_json(&value.to_string());
    enrich_claim_scopes(&mut claims, value);
    claims
}

#[must_use]
pub fn parse_work_json(value: &serde_json::Value) -> Vec<crate::core::WorkRow> {
    kiln_ui_core::fleet_snapshot::parse_work_json(&value.to_string())
}

pub(crate) fn parse_work_sources(value: Option<&serde_json::Value>) -> Vec<String> {
    let Some(arr) = value.and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len().min(MAX_WORK_SOURCES));
    for src in arr {
        if out.len() >= MAX_WORK_SOURCES {
            break;
        }
        if let Some(raw) = src.as_str() {
            let cleaned = crate::core::schema::clean_inline_text(raw);
            if !cleaned.is_empty() {
                out.push(cleaned);
            }
            continue;
        }
        let Some(obj) = src.as_object() else {
            continue;
        };
        let kind = obj
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .unwrap_or_default();
        let native_id = obj
            .get("native_id")
            .or_else(|| obj.get("slug"))
            .or_else(|| obj.get("id"))
            .or_else(|| obj.get("source").and_then(|s| s.get("id")))
            .and_then(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .unwrap_or_default();
        let formatted = match (kind.is_empty(), native_id.is_empty()) {
            (false, false) => format!("{kind}: {native_id}"),
            (false, true) => kind,
            (true, false) => native_id,
            (true, true) => continue,
        };
        out.push(formatted);
    }
    out
}
