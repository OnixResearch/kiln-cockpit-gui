//! Merge-train entry and active-batch JSON parsers.

pub(crate) type ParsedActiveBatch = (
    Option<String>,
    Vec<u64>,
    bool,
    Option<crate::core::MergeTrainActiveBatchView>,
);

fn parse_entry_touched_paths(inner: &serde_json::Value) -> Vec<String> {
    inner
        .get("touched_paths")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(crate::core::schema::clean_inline_text)
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn parse_merge_train_entry_value(
    raw: &serde_json::Value,
    default_repo: Option<&str>,
    default_branch: &str,
    default_status: &str,
    position: usize,
) -> Option<crate::core::MergeTrainEntryView> {
    let inner = raw.get("entry").filter(|v| v.is_object()).unwrap_or(raw);
    let pr_number = inner.get("pr_number").and_then(serde_json::Value::as_u64)?;
    let entry_repo = crate::core::codec::amber::alpha::non_empty_clean_str(inner, "repository")
        .or(default_repo)
        .unwrap_or("")
        .to_owned();
    let entry_branch =
        crate::core::codec::amber::alpha::non_empty_clean_str(inner, "target_branch")
            .unwrap_or(default_branch)
            .to_owned();
    let head_sha = crate::core::codec::amber::alpha::non_empty_clean_str(inner, "head_sha")
        .or_else(|| crate::core::codec::amber::alpha::non_empty_clean_str(inner, "sha"))
        .unwrap_or("")
        .to_owned();
    let change_id = crate::core::codec::amber::alpha::non_empty_clean_str(inner, "change_id")
        .map(ToOwned::to_owned);
    let author = crate::core::codec::amber::alpha::non_empty_clean_str(inner, "author")
        .unwrap_or("")
        .to_owned();
    let is_reviewed = inner
        .get("reviewed")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let last_green_ms = inner
        .get("last_green_ms")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let enqueued_at_ms = inner
        .get("enqueued_at_ms")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let fifo_skips = inner
        .get("fifo_skips")
        .and_then(serde_json::Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let status = crate::core::codec::amber::alpha::non_empty_clean_str(raw, "status")
        .or_else(|| crate::core::codec::amber::alpha::non_empty_clean_str(inner, "status"))
        .unwrap_or(default_status)
        .to_owned();
    Some(crate::core::MergeTrainEntryView {
        position,
        pr_number,
        repository: entry_repo,
        target_branch: entry_branch,
        head_sha,
        change_id,
        author,
        reviewed: is_reviewed,
        status,
        last_green_ms,
        enqueued_at_ms,
        touched_paths: parse_entry_touched_paths(inner),
        fifo_skips,
    })
}

pub(crate) fn parse_merge_train_entry_list(
    raw: Option<&serde_json::Value>,
    default_repo: Option<&str>,
    default_branch: &str,
    default_status: &str,
) -> Vec<crate::core::MergeTrainEntryView> {
    raw.and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    parse_merge_train_entry_value(
                        item,
                        default_repo,
                        default_branch,
                        default_status,
                        0,
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn parse_merge_train_active_batch(
    raw: Option<&serde_json::Value>,
    default_repo: Option<&str>,
    default_branch: &str,
) -> Option<ParsedActiveBatch> {
    let Some(batch_val) = raw.filter(|v| !v.is_null()) else {
        return Some((None, Vec::new(), false, None));
    };
    let batch = batch_val.as_object()?;
    let bid = crate::core::codec::amber::alpha::non_empty_clean_str(batch_val, "batch_id")
        .map(ToOwned::to_owned);
    let is_bisect = batch
        .get("is_bisect_probe")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let status_label = if is_bisect { "bisecting" } else { "testing" };
    let entries = parse_merge_train_entry_list(
        batch.get("entries"),
        default_repo,
        default_branch,
        status_label,
    );
    let prs = if !entries.is_empty() {
        entries.iter().map(|e| e.pr_number).collect()
    } else {
        batch
            .get("pr_numbers")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_u64)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let active_view = bid
        .clone()
        .map(|batch_id| crate::core::MergeTrainActiveBatchView {
            batch_id,
            repository: crate::core::codec::amber::alpha::non_empty_clean_str(
                batch_val,
                "repository",
            )
            .or(default_repo)
            .unwrap_or("")
            .to_owned(),
            target_branch: crate::core::codec::amber::alpha::non_empty_clean_str(
                batch_val,
                "target_branch",
            )
            .unwrap_or(default_branch)
            .to_owned(),
            base_sha: crate::core::codec::amber::alpha::non_empty_clean_str(batch_val, "base_sha")
                .unwrap_or("")
                .to_owned(),
            entries,
            planned_at_ms: batch
                .get("planned_at_ms")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0),
            is_bisect_probe: is_bisect,
            conflict_iterations: batch
                .get("conflict_iterations")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0),
        });
    Some((bid, prs, is_bisect, active_view))
}
