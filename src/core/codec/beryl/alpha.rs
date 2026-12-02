//! Merge-train tone/filter helpers and typed DTO conversions.

/// Classify a merge train entry status into its semantic [`crate::core::SignalTone`].
#[cfg(test)]
#[must_use]
pub fn classify_merge_train_status_tone(status: &str) -> crate::core::SignalTone {
    match status.trim().to_ascii_lowercase().as_str() {
        "landed" | "merged" | "passed" | "ready" => crate::core::SignalTone::Success,
        "testing" | "running" | "in_flight" | "batch_ci" => crate::core::SignalTone::Info,
        "bisecting" | "paused" | "autofix" | "conflicted" => crate::core::SignalTone::Warning,
        "ejected" | "failed" | "kickback" | "error" => crate::core::SignalTone::Danger,
        _ => crate::core::SignalTone::Queued,
    }
}

/// Returns `true` when `filter` matches a merge train queue entry's PR number,
/// repository, branch, head SHA, author, change ID, status, or touched paths.
#[must_use]
pub fn merge_train_entry_matches_filter(
    entry: &crate::core::MergeTrainEntryView,
    filter: &str,
) -> bool {
    let pr_label = format!("pr #{}", entry.pr_number);
    let pr_hash = format!("#{}", entry.pr_number);
    crate::core::matches_filter(filter, &pr_label)
        || crate::core::matches_filter(filter, &pr_hash)
        || crate::core::matches_filter(filter, &entry.repository)
        || crate::core::matches_filter(filter, &entry.target_branch)
        || crate::core::matches_filter(filter, &entry.head_sha)
        || crate::core::matches_filter(filter, &entry.author)
        || crate::core::matches_filter(filter, &entry.status)
        || entry
            .change_id
            .as_deref()
            .is_some_and(|cid| crate::core::matches_filter(filter, cid))
        || entry
            .touched_paths
            .iter()
            .any(|path| crate::core::matches_filter(filter, path))
}

pub(crate) fn metric_u64(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> u64 {
    obj.get(key)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0)
}

pub(crate) fn merge_train_metrics_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainMetricsDto,
) -> crate::core::MergeTrainMetricsView {
    crate::core::MergeTrainMetricsView {
        enqueued_total: dto.enqueued_total,
        landed_total: dto.landed_total,
        auto_dequeued_sync_total: dto.auto_dequeued_sync_total,
        mechanical_autofix_total: dto.mechanical_autofix_total,
        logic_kickback_total: dto.logic_kickback_total,
        batch_ci_runs_total: dto.batch_ci_runs_total,
        bisect_ejected_total: dto.bisect_ejected_total,
        interacting_pair_ejected_total: dto.interacting_pair_ejected_total,
        target_drift_invalidations_total: dto.target_drift_invalidations_total,
        total_wait_ms: dto.total_wait_ms,
        conflict_iterations_total: dto.conflict_iterations_total,
        conflict_aware_reorders_total: dto.conflict_aware_reorders_total,
    }
}

pub(crate) fn clean_touched_paths(raw: Vec<String>) -> Vec<String> {
    raw.into_iter()
        .map(|p| crate::core::schema::clean_inline_text(&p))
        .filter(|p| !p.is_empty())
        .collect()
}

fn merge_train_path_rule_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainPathMatchRuleDto,
) -> crate::core::MergeTrainPathMatchRuleView {
    match dto {
        kiln_fleet_core::wire_types::MergeTrainPathMatchRuleDto::Exact(p) => {
            crate::core::MergeTrainPathMatchRuleView::Exact(crate::core::schema::clean_inline_text(
                &p,
            ))
        }
        kiln_fleet_core::wire_types::MergeTrainPathMatchRuleDto::GlobSuffix(p) => {
            crate::core::MergeTrainPathMatchRuleView::GlobSuffix(
                crate::core::schema::clean_inline_text(&p),
            )
        }
        kiln_fleet_core::wire_types::MergeTrainPathMatchRuleDto::Prefix(p) => {
            crate::core::MergeTrainPathMatchRuleView::Prefix(
                crate::core::schema::clean_inline_text(&p),
            )
        }
    }
}

fn merge_train_allowlist_rule_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainAllowlistRuleDto,
) -> crate::core::MergeTrainAllowlistRuleView {
    crate::core::MergeTrainAllowlistRuleView {
        matcher: merge_train_path_rule_from_dto(dto.matcher),
        regenerator_id: crate::core::schema::clean_inline_text(&dto.regenerator_id),
    }
}

pub(crate) fn merge_train_policy_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainPolicySummaryDto,
) -> crate::core::MergeTrainPolicySummaryView {
    let allowlist_rules: Vec<crate::core::MergeTrainAllowlistRuleView> = dto
        .allowlist_rules
        .into_iter()
        .map(merge_train_allowlist_rule_from_dto)
        .collect();
    let allowlist_rules_count = if dto.allowlist_rules_count > 0 {
        dto.allowlist_rules_count
    } else {
        allowlist_rules.len()
    };
    crate::core::MergeTrainPolicySummaryView {
        grouping_mode: crate::core::schema::clean_inline_text(&dto.grouping_mode),
        max_batch_size: dto.max_batch_size,
        batch_wait_ms: dto.batch_wait_ms,
        green_window_ms: dto.green_window_ms,
        max_conflict_iterations: dto.max_conflict_iterations,
        max_fifo_skips: dto.max_fifo_skips,
        allowlist_rules_count,
        allowlist_rules,
    }
}

fn merge_train_skipped_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainSkippedPrPreviewDto,
) -> crate::core::MergeTrainSkippedPrPreviewView {
    crate::core::MergeTrainSkippedPrPreviewView {
        pr_number: dto.pr_number,
        overlapping_paths: clean_touched_paths(dto.overlapping_paths),
        overlapping_prs: dto.overlapping_prs,
        fifo_skips: dto.fifo_skips,
        is_barrier: dto.is_barrier,
    }
}

pub(crate) fn merge_train_preview_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainNextBatchPreviewDto,
) -> crate::core::MergeTrainNextBatchPreviewView {
    crate::core::MergeTrainNextBatchPreviewView {
        planned_prs: dto.planned_prs,
        skipped_prs: dto
            .skipped_prs
            .into_iter()
            .map(merge_train_skipped_from_dto)
            .collect(),
        barrier_pr: dto.barrier_pr,
        wait_remaining_ms: dto.wait_remaining_ms,
        flush_ready: dto.flush_ready,
    }
}

fn merge_train_conflict_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainConflictLocationDto,
) -> crate::core::MergeTrainConflictLocationView {
    crate::core::MergeTrainConflictLocationView {
        path: crate::core::schema::clean_inline_text(&dto.path),
        line: dto.line,
    }
}

pub(crate) fn merge_train_event_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainEventDto,
) -> crate::core::MergeTrainEventView {
    crate::core::MergeTrainEventView {
        schema_version: dto.schema_version,
        kind: crate::core::schema::clean_inline_text(&dto.kind),
        repository: crate::core::schema::clean_inline_text(&dto.repository),
        target_branch: crate::core::schema::clean_inline_text(&dto.target_branch),
        timestamp_ms: dto.timestamp_ms,
        batch_id: crate::core::schema::clean_opt_string(dto.batch_id),
        pr_numbers: dto.pr_numbers,
        landed_sha: crate::core::schema::clean_opt_string(dto.landed_sha),
        base_sha: crate::core::schema::clean_opt_string(dto.base_sha),
        conflicts: dto
            .conflicts
            .into_iter()
            .map(merge_train_conflict_from_dto)
            .collect(),
        actor: crate::core::schema::clean_opt_string(dto.actor),
        details: crate::core::schema::clean_opt_string(dto.details),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TrainStatusFlags {
    pub(crate) is_active_bisect: bool,
    pub(crate) is_paused: bool,
}

pub(crate) fn derive_merge_train_entry_status(
    pr_number: u64,
    active_batch_prs: &[u64],
    flags: TrainStatusFlags,
) -> String {
    if active_batch_prs.contains(&pr_number) {
        if flags.is_active_bisect {
            "bisecting".to_owned()
        } else {
            "testing".to_owned()
        }
    } else if flags.is_paused {
        "paused".to_owned()
    } else {
        "queued".to_owned()
    }
}
