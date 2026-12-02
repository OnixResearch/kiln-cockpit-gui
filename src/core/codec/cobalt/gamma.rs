//! Legacy work-item metadata enrichment from attempts and dispatch status payloads.

const MAX_FALLBACK_ENTRIES: usize = 8_192;

type AttemptCountsMap = std::collections::BTreeMap<String, (u32, u32, bool)>;

fn collect_deferred_by_work(
    dispatch_val: Option<&serde_json::Value>,
) -> std::collections::BTreeMap<String, String> {
    let mut deferred_by_work = std::collections::BTreeMap::new();
    let Some(items) = dispatch_val
        .and_then(|d| d.pointer("/last_tick/deferred"))
        .and_then(serde_json::Value::as_array)
    else {
        return deferred_by_work;
    };
    for item in items {
        if deferred_by_work.len() >= MAX_FALLBACK_ENTRIES {
            break;
        }
        if let (Some(work_id), Some(reason)) = (
            item.get("work").and_then(serde_json::Value::as_str),
            item.get("reason").and_then(serde_json::Value::as_str),
        ) {
            let cleaned = crate::core::schema::clean_inline_text(reason);
            if !cleaned.is_empty() {
                deferred_by_work
                    .entry(work_id.to_owned())
                    .or_insert(cleaned);
            }
        }
    }
    deferred_by_work
}

fn collect_attempt_counts(
    attempts_val: Option<&serde_json::Value>,
) -> (AttemptCountsMap, AttemptCountsMap) {
    let mut by_work_id = std::collections::BTreeMap::new();
    let mut by_repo_title = std::collections::BTreeMap::new();
    let Some(rows) = attempts_val
        .and_then(|a| a.get("attempts"))
        .and_then(serde_json::Value::as_array)
    else {
        return (by_work_id, by_repo_title);
    };
    for attempt in rows {
        let phase = attempt
            .get("phase")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_active = matches!(
            phase.as_str(),
            "claimed" | "executing" | "verifying" | "publishing" | "terminating"
        );
        let is_terminal_failure = matches!(phase.as_str(), "blocked" | "failed" | "cancelled");
        let record_counts = |acc: &mut (u32, u32, bool)| {
            acc.0 = acc.0.saturating_add(1);
            if is_terminal_failure {
                acc.1 = acc.1.saturating_add(1);
            }
            if is_active {
                acc.2 = true;
            }
        };
        if by_work_id.len() < MAX_FALLBACK_ENTRIES
            && let Some(work_id) = attempt.get("work").and_then(serde_json::Value::as_str)
        {
            record_counts(
                by_work_id
                    .entry(work_id.to_owned())
                    .or_insert((0, 0, false)),
            );
        }
        if by_repo_title.len() < MAX_FALLBACK_ENTRIES
            && let (Some(repo), Some(title)) = (
                attempt
                    .get("repository")
                    .and_then(serde_json::Value::as_str),
                attempt.get("title").and_then(serde_json::Value::as_str),
            )
        {
            record_counts(
                by_repo_title
                    .entry(crate::core::work_meta_key(repo, title))
                    .or_insert((0, 0, false)),
            );
        }
    }
    (by_work_id, by_repo_title)
}

/// Fill missing [`crate::core::WorkItemMeta`] fields from raw `/v1/attempts` and
/// `/v1/dispatch/status` payloads when talking to an older `kiln-fleet` server that
/// omits rich `/v1/work` fields.
pub fn enrich_work_meta_with_fallbacks(
    work: &[crate::core::WorkRow],
    meta: &mut std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    attempts_val: Option<&serde_json::Value>,
    dispatch_val: Option<&serde_json::Value>,
) {
    let deferred_by_work = collect_deferred_by_work(dispatch_val);
    let (by_work_id, by_repo_title) = collect_attempt_counts(attempts_val);

    for row in work {
        let key = crate::core::work_meta_key(&row.repository, &row.title);
        let entry = meta.entry(key.clone()).or_default();

        if entry.deferral_reason.is_none()
            && !entry.identity.is_empty()
            && let Some(reason) = deferred_by_work.get(&entry.identity)
        {
            entry.deferral_reason = Some(reason.clone());
        }

        if !entry.has_server_budget && attempts_val.is_some() {
            let counts = (!entry.identity.is_empty())
                .then(|| by_work_id.get(&entry.identity).copied())
                .flatten()
                .or_else(|| by_repo_title.get(&key).copied());
            if let Some((total, terminal_fail, has_active)) = counts {
                entry.attempt_count = total;
                if !row.blocked && !has_active && terminal_fail >= 2 {
                    entry.exhausted = true;
                }
            }
        }

        if entry
            .deferral_reason
            .as_deref()
            .is_some_and(|r| r.to_ascii_lowercase().contains("exhausted"))
        {
            entry.exhausted = true;
        }

        if entry.dispatch_target.is_empty() {
            entry.dispatch_target = if row.blocked {
                "blocked".to_owned()
            } else if row.interactive {
                "fleet".to_owned()
            } else {
                "lattice".to_owned()
            };
        }

        if entry.deferral_reason.is_none() {
            if entry.exhausted {
                entry.deferral_reason = Some("attempt budget exhausted".to_owned());
            } else if !row.blocked && !row.interactive {
                entry.deferral_reason =
                    Some("work does not permit interactive_agent; left for Lattice".to_owned());
            }
        }
    }
}
