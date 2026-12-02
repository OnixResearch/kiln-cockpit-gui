//! Work-item metadata and queue summary extraction from `/v1/work`.

const MAX_WORK_META_ENTRIES: usize = 8_192;

fn clean_multiline_outcome(raw: &str) -> String {
    raw.chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect::<String>()
        .trim()
        .to_owned()
}

fn parse_work_source_kind(row: &serde_json::Value) -> String {
    row.get("source_kind")
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| {
            row.get("sources")
                .and_then(serde_json::Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|src| src.get("kind"))
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned)
        })
        .unwrap_or_default()
}

fn parse_single_work_meta(
    row: &serde_json::Value,
    key_name: &str,
) -> Option<(String, crate::core::WorkItemMeta)> {
    if !row.is_object() {
        return None;
    }
    let repository = row
        .get("repository")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("repo");
    let title = row
        .get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("(untitled)");
    let identity = row
        .get("identity")
        .or_else(|| row.get("work_id"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let requested_outcome = row
        .get("requested_outcome")
        .and_then(serde_json::Value::as_str)
        .map(clean_multiline_outcome)
        .filter(|s| !s.is_empty());
    let has_server_budget = row
        .get("exhausted")
        .and_then(serde_json::Value::as_bool)
        .is_some();
    let is_exhausted = row
        .get("exhausted")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let dispatch_target = row
        .get("dispatch_target")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| if key_name == "blocked" { "blocked" } else { "" })
        .to_owned();
    let item = crate::core::WorkItemMeta {
        work_id: identity.clone(),
        identity,
        requested_outcome,
        revision: row.get("revision").and_then(serde_json::Value::as_u64),
        sources: super::alpha::parse_work_sources(row.get("sources")),
        exhausted: is_exhausted,
        attempt_count: crate::core::codec::amber::alpha::opt_u32(row, "attempt_count").unwrap_or(0),
        budget_attempts: crate::core::codec::amber::alpha::opt_u32(row, "budget_attempts"),
        dispatch_target,
        deferral_reason: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("deferral_reason"),
        ),
        permitted_paths: crate::core::codec::amber::alpha::clean_string_list(
            row.get("permitted_paths")
                .and_then(serde_json::Value::as_array),
        ),
        source_kind: parse_work_source_kind(row),
        blocked_reasons: crate::core::codec::amber::alpha::clean_string_list(
            row.get("reasons").and_then(serde_json::Value::as_array),
        ),
        has_server_budget,
        tenant: crate::core::codec::amber::alpha::non_empty_json_string(row.get("tenant")),
        owner: crate::core::codec::amber::alpha::non_empty_json_string(
            row.get("owner")
                .or_else(|| row.get("actor"))
                .or_else(|| row.get("admitted_by")),
        ),
    };
    Some((crate::core::work_meta_key(repository, title), item))
}

/// Extract per-item [`crate::core::WorkItemMeta`] and [`crate::core::WorkQueueSummary`] from raw
/// `/v1/work` JSON (or the `"work"` object inside `/v1/snapshot`).
#[must_use]
pub fn parse_work_meta_and_summary(
    value: &serde_json::Value,
) -> (
    std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    crate::core::WorkQueueSummary,
) {
    let mut meta = std::collections::BTreeMap::new();
    let ranked_arr = value.get("ranked").and_then(serde_json::Value::as_array);
    let blocked_arr = value.get("blocked").and_then(serde_json::Value::as_array);

    let ready_unclaimed =
        crate::core::codec::amber::alpha::opt_u32(value, "ready_unclaimed").unwrap_or(0);
    let total_ranked = crate::core::codec::amber::alpha::opt_u32(value, "total_ranked")
        .unwrap_or_else(|| {
            ranked_arr
                .and_then(|arr| u32::try_from(arr.len()).ok())
                .unwrap_or(0)
        });
    let total_blocked = crate::core::codec::amber::alpha::opt_u32(value, "total_blocked")
        .unwrap_or_else(|| {
            blocked_arr
                .and_then(|arr| u32::try_from(arr.len()).ok())
                .unwrap_or(0)
        });
    let is_truncated = value
        .get("truncated")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);

    for (key_name, rows) in [("ranked", ranked_arr), ("blocked", blocked_arr)] {
        let Some(rows) = rows else {
            continue;
        };
        for row in rows {
            if meta.len() >= MAX_WORK_META_ENTRIES {
                break;
            }
            if let Some((key, item)) = parse_single_work_meta(row, key_name) {
                meta.entry(key).or_insert(item);
            }
        }
    }

    (
        meta,
        crate::core::WorkQueueSummary {
            ready_unclaimed,
            total_ranked,
            total_blocked,
            truncated: is_truncated,
        },
    )
}
