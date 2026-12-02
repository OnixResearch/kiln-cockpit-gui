//! Merge-train reorder, enqueue payload building, form validation, and dequeue reason checks.

fn validate_merge_train_ident(field: &str, raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err(format!("{field} must not contain control characters."));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > crate::core::MAX_MERGE_TRAIN_IDENT_BYTES {
        return Err(format!(
            "{field} must be 1..={} bytes.",
            crate::core::MAX_MERGE_TRAIN_IDENT_BYTES
        ));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(format!("{field} must not contain whitespace."));
    }
    Ok(trimmed.to_owned())
}

fn validate_optional_merge_train_actor(actor: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = actor else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_control)
        || trimmed.len() > crate::core::MAX_MERGE_TRAIN_IDENT_BYTES
    {
        return Err(format!(
            "Merge train actor must be <= {} bytes without control characters.",
            crate::core::MAX_MERGE_TRAIN_IDENT_BYTES
        ));
    }
    if trimmed.eq_ignore_ascii_case("anonymous")
        || trimmed.eq_ignore_ascii_case("anon")
        || trimmed.eq_ignore_ascii_case("unknown")
    {
        return Err("Merge train actor cannot be anonymous/unknown.".to_owned());
    }
    Ok(Some(trimmed.to_owned()))
}

/// Build validated JSON payload for `POST /v1/merge-train/reorder`.
pub(crate) fn build_merge_train_reorder_payload(
    pr_number: u64,
    new_position: usize,
    actor: Option<&str>,
) -> Result<serde_json::Value, String> {
    if pr_number == 0 {
        return Err("PR number must be greater than zero.".to_owned());
    }
    if new_position == 0 {
        return Err("Queue position must be 1 or greater.".to_owned());
    }
    let validated_actor = validate_optional_merge_train_actor(actor)?;
    let mut obj = serde_json::Map::new();
    obj.insert("pr_number".to_owned(), serde_json::json!(pr_number));
    obj.insert("new_position".to_owned(), serde_json::json!(new_position));
    if let Some(a) = validated_actor {
        obj.insert("actor".to_owned(), serde_json::Value::String(a));
    }
    Ok(serde_json::Value::Object(obj))
}

/// Build validated JSON payload for `POST /v1/merge-train/enqueue`.
pub fn build_merge_train_enqueue_payload(
    spec: &crate::core::MergeTrainEnqueueSpec<'_>,
) -> Result<serde_json::Value, String> {
    if spec.pr_number == 0 {
        return Err("PR number must be greater than zero.".to_owned());
    }
    let repo = crate::core::schema::validate_repo_slug(spec.repository)?.into_inner();
    let branch = validate_merge_train_ident("Target branch", spec.target_branch)?;
    if branch.eq_ignore_ascii_case("main") || branch.eq_ignore_ascii_case("master") {
        return Err(
            "Merge train is dev-only: enqueuing against 'main' or 'master' is forbidden."
                .to_owned(),
        );
    }
    let sha = validate_merge_train_ident("Head SHA", spec.head_sha)?;
    if !(7..=64).contains(&sha.len()) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Head SHA must be 7..=64 hexadecimal characters.".to_owned());
    }
    let clean_author = validate_merge_train_ident("PR author", spec.author)?;
    let clean_change_id = match spec.change_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(validate_merge_train_ident("Change ID", raw)?),
        None => None,
    };
    let validated_actor = validate_optional_merge_train_actor(spec.actor)?;
    let mut obj = serde_json::Map::new();
    obj.insert("pr_number".to_owned(), serde_json::json!(spec.pr_number));
    obj.insert("repository".to_owned(), serde_json::Value::String(repo));
    obj.insert(
        "target_branch".to_owned(),
        serde_json::Value::String(branch),
    );
    obj.insert("head_sha".to_owned(), serde_json::Value::String(sha));
    if let Some(cid) = clean_change_id {
        obj.insert("change_id".to_owned(), serde_json::Value::String(cid));
    }
    obj.insert("author".to_owned(), serde_json::Value::String(clean_author));
    if let Some(a) = validated_actor {
        obj.insert("actor".to_owned(), serde_json::Value::String(a));
    }
    obj.insert(
        "reviewed".to_owned(),
        serde_json::Value::Bool(spec.is_reviewed),
    );
    if let Some(ts) = spec.last_green_ms.filter(|&v| v > 0) {
        obj.insert("last_green_ms".to_owned(), serde_json::json!(ts));
    }
    let clean_paths: Vec<String> = spec
        .touched_paths
        .iter()
        .map(|p| crate::core::schema::clean_inline_text(p))
        .filter(|p| !p.is_empty())
        .collect();
    if !clean_paths.is_empty() {
        obj.insert("touched_paths".to_owned(), serde_json::json!(clean_paths));
    }
    Ok(serde_json::Value::Object(obj))
}

fn collect_existing_train_prs(mt: Option<&crate::core::MergeTrainStatusView>) -> Vec<u64> {
    let Some(status) = mt else {
        return Vec::new();
    };
    let projected = crate::core::project_merge_queue_rows(status);
    let mut prs: Vec<u64> = Vec::with_capacity(projected.len() + status.active_batch_prs.len());
    for row in projected {
        prs.push(row.entry.pr_number);
    }
    for &pr in &status.active_batch_prs {
        if !prs.contains(&pr) {
            prs.push(pr);
        }
    }
    prs
}

/// Validate the inline `+ ENQUEUE PR` drawer form against caller auth and live merge train
/// state, minting a sealed [`crate::core::PendingMutation::MergeTrainEnqueue`].
pub fn validate_merge_train_enqueue_form(
    auth: &kiln_fleet_core::action_witnesses::CallerAuthContext<'_>,
    mt: Option<&crate::core::MergeTrainStatusView>,
    form: &crate::core::MergeTrainEnqueueForm,
    actor: Option<&str>,
    now_ms: u64,
) -> Result<crate::core::PendingMutation, String> {
    let pr_number = form
        .pr_number
        .trim()
        .trim_start_matches('#')
        .parse::<u64>()
        .map_err(|_| "Enter a valid positive PR number (e.g. 410).".to_owned())?;
    let touched_paths: Vec<String> = form
        .touched_paths
        .split([',', '\n'])
        .map(crate::core::schema::clean_inline_text)
        .filter(|p| !p.is_empty())
        .collect();
    let change_id = {
        let cleaned = crate::core::schema::clean_inline_text(&form.change_id);
        (!cleaned.is_empty()).then_some(cleaned)
    };
    let last_green_ms = (now_ms > 0).then_some(now_ms);
    let _payload = build_merge_train_enqueue_payload(&crate::core::MergeTrainEnqueueSpec {
        pr_number,
        repository: &form.repository,
        target_branch: &form.target_branch,
        head_sha: &form.head_sha,
        change_id: change_id.as_deref(),
        author: &form.author,
        is_reviewed: form.reviewed,
        last_green_ms,
        touched_paths: &touched_paths,
        actor,
    })?;
    let existing_prs = collect_existing_train_prs(mt);
    let train_repository = mt.and_then(|s| s.repository.as_deref());
    let train_target_branch = mt
        .map(|s| s.target_branch.as_str())
        .filter(|s| !s.trim().is_empty());
    let witness = kiln_fleet_core::action_witnesses::prove_merge_train_enqueue(
        auth,
        actor.unwrap_or(""),
        &kiln_fleet_core::action_witnesses::MergeTrainEnqueueInput {
            pr_number,
            repository: &form.repository,
            target_branch: &form.target_branch,
            head_sha: &form.head_sha,
            reviewed: form.reviewed,
            train_repository,
            train_target_branch,
            existing_pr_numbers: &existing_prs,
            active_entry_count: existing_prs.len(),
            max_train_entries: crate::core::MAX_MERGE_TRAIN_ENTRIES,
        },
    )
    .map_err(|b| b.reason())?;
    Ok(crate::core::PendingMutation::MergeTrainEnqueue {
        witness,
        change_id,
        author: crate::core::schema::clean_inline_text(&form.author),
        last_green_ms,
        touched_paths,
    })
}

/// Validate a Tier-3 merge-train dequeue/eject reason (non-empty, bounded length).
pub fn normalize_merge_train_dequeue_reason(raw: &str) -> Result<String, String> {
    let cleaned = crate::core::schema::clean_inline_text(raw);
    if cleaned.is_empty() {
        return Err("Tier-3 safety: provide a non-empty reason before ejecting a PR.".to_owned());
    }
    if cleaned.chars().count() > crate::core::MAX_MERGE_TRAIN_REASON_LEN {
        return Err(format!(
            "Eject reason exceeds {} characters.",
            crate::core::MAX_MERGE_TRAIN_REASON_LEN
        ));
    }
    Ok(cleaned)
}
