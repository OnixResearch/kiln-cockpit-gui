//! Merge-train status JSON decoder (typed DTO and legacy fallback).

fn build_queued_entry_from_dto(
    idx: usize,
    queued: kiln_fleet_core::wire_types::MergeTrainQueuedEntryDto,
    raw_item: Option<&serde_json::Value>,
    ctx: &super::theta::beta::LegacyQueueContext<'_>,
) -> crate::core::MergeTrainEntryView {
    let explicit_status = raw_item.and_then(super::theta::beta::explicit_queue_item_status);
    let pr_number = queued.entry.pr_number;
    let cleaned_repo = crate::core::schema::clean_inline_text(&queued.entry.repository);
    let entry_repo = if cleaned_repo.is_empty() {
        ctx.repository.unwrap_or_default().to_owned()
    } else {
        cleaned_repo
    };
    let cleaned_branch = crate::core::schema::clean_inline_text(&queued.entry.target_branch);
    let entry_branch = if cleaned_branch.is_empty() {
        ctx.target_branch.to_owned()
    } else {
        cleaned_branch
    };
    crate::core::MergeTrainEntryView {
        position: if queued.position > 0 {
            queued.position
        } else {
            idx + 1
        },
        pr_number,
        repository: entry_repo,
        target_branch: entry_branch,
        head_sha: crate::core::schema::clean_inline_text(&queued.entry.head_sha),
        change_id: crate::core::schema::clean_opt_string(queued.entry.change_id),
        author: crate::core::schema::clean_inline_text(&queued.entry.author),
        reviewed: queued.entry.reviewed,
        status: explicit_status.map(ToOwned::to_owned).unwrap_or_else(|| {
            super::alpha::derive_merge_train_entry_status(
                pr_number,
                ctx.active_batch_prs,
                super::alpha::TrainStatusFlags {
                    is_active_bisect: ctx.is_active_bisect,
                    is_paused: ctx.is_paused,
                },
            )
        }),
        last_green_ms: queued.entry.last_green_ms,
        enqueued_at_ms: queued.entry.enqueued_at_ms,
        touched_paths: super::alpha::clean_touched_paths(queued.entry.touched_paths),
        fifo_skips: queued.entry.fifo_skips,
    }
}

fn parse_merge_train_from_dto(
    dto: kiln_fleet_core::wire_types::MergeTrainStatusDto,
    obj: &serde_json::Map<String, serde_json::Value>,
    target_branch: String,
    is_paused: bool,
) -> Option<crate::core::MergeTrainStatusView> {
    let repository = crate::core::schema::clean_opt_string(dto.repository);
    let (active_batch_id, active_batch_prs, is_active_bisect, active_batch) =
        super::beta::parse_merge_train_active_batch(
            dto.active_batch.as_ref(),
            repository.as_deref(),
            &target_branch,
        )?;
    let (bisect_phase, bisect_root_batch_id, bisect) =
        super::theta::alpha::parse_merge_train_bisect(
            dto.bisect.as_ref(),
            repository.as_deref(),
            &target_branch,
        )?;
    let schema_version = if dto.schema_version == 0 {
        1
    } else {
        dto.schema_version
    };
    let raw_rows = obj.get("queue").and_then(serde_json::Value::as_array);
    let ctx = super::theta::beta::LegacyQueueContext {
        repository: repository.as_deref(),
        target_branch: &target_branch,
        active_batch_prs: &active_batch_prs,
        is_active_bisect,
        is_paused,
    };
    let queue = dto
        .queue
        .into_iter()
        .enumerate()
        .map(|(idx, q)| {
            build_queued_entry_from_dto(idx, q, raw_rows.and_then(|r| r.get(idx)), &ctx)
        })
        .collect();
    let recent_events = dto
        .recent_events
        .into_iter()
        .map(super::alpha::merge_train_event_from_dto)
        .collect();
    Some(crate::core::MergeTrainStatusView {
        schema_version,
        repository,
        target_branch,
        target_base_sha: crate::core::schema::clean_opt_string(dto.target_base_sha),
        paused: is_paused,
        paused_by: crate::core::schema::clean_opt_string(dto.paused_by),
        paused_reason: crate::core::schema::clean_opt_string(dto.paused_reason),
        paused_at_ms: dto.paused_at_ms,
        active_batch_id,
        active_batch_prs,
        active_batch_is_bisect: is_active_bisect,
        active_batch,
        bisect_phase,
        bisect_root_batch_id,
        bisect,
        queue,
        metrics: super::alpha::merge_train_metrics_from_dto(dto.metrics),
        policy: dto.policy.map(super::alpha::merge_train_policy_from_dto),
        next_batch_preview: dto
            .next_batch_preview
            .map(super::alpha::merge_train_preview_from_dto),
        recent_events,
    })
}

fn parse_legacy_optional_extras(
    obj: &serde_json::Map<String, serde_json::Value>,
) -> (
    Option<crate::core::MergeTrainPolicySummaryView>,
    Option<crate::core::MergeTrainNextBatchPreviewView>,
    Vec<crate::core::MergeTrainEventView>,
) {
    let policy = obj
        .get("policy")
        .filter(|v| v.is_object())
        .and_then(|v| {
            serde_json::from_value::<kiln_fleet_core::wire_types::MergeTrainPolicySummaryDto>(
                v.clone(),
            )
            .ok()
        })
        .map(super::alpha::merge_train_policy_from_dto);
    let next_batch_preview = obj
        .get("next_batch_preview")
        .filter(|v| v.is_object())
        .and_then(|v| {
            serde_json::from_value::<kiln_fleet_core::wire_types::MergeTrainNextBatchPreviewDto>(
                v.clone(),
            )
            .ok()
        })
        .map(super::alpha::merge_train_preview_from_dto);
    let recent_events = obj
        .get("recent_events")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    serde_json::from_value::<kiln_fleet_core::wire_types::MergeTrainEventDto>(
                        v.clone(),
                    )
                    .ok()
                })
                .map(super::alpha::merge_train_event_from_dto)
                .collect()
        })
        .unwrap_or_default();
    (policy, next_batch_preview, recent_events)
}

fn parse_merge_train_legacy(
    value: &serde_json::Value,
    obj: &serde_json::Map<String, serde_json::Value>,
    target_branch: String,
    is_paused: bool,
) -> Option<crate::core::MergeTrainStatusView> {
    let schema_version = obj
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(1);
    let repository = crate::core::codec::amber::alpha::non_empty_clean_str(value, "repository")
        .map(ToOwned::to_owned);
    let (active_batch_id, active_batch_prs, is_active_bisect, active_batch) =
        super::beta::parse_merge_train_active_batch(
            obj.get("active_batch"),
            repository.as_deref(),
            &target_branch,
        )?;
    let (bisect_phase, bisect_root_batch_id, bisect) =
        super::theta::alpha::parse_merge_train_bisect(
            obj.get("bisect"),
            repository.as_deref(),
            &target_branch,
        )?;
    let ctx = super::theta::beta::LegacyQueueContext {
        repository: repository.as_deref(),
        target_branch: &target_branch,
        active_batch_prs: &active_batch_prs,
        is_active_bisect,
        is_paused,
    };
    let queue = super::theta::beta::parse_legacy_queue_rows(obj.get("queue"), &ctx)?;
    let metrics = super::theta::beta::parse_legacy_metrics(obj.get("metrics"))?;
    let (policy, next_batch_preview, recent_events) = parse_legacy_optional_extras(obj);
    Some(crate::core::MergeTrainStatusView {
        schema_version,
        repository,
        target_branch,
        target_base_sha: crate::core::codec::amber::alpha::non_empty_clean_str(
            value,
            "target_base_sha",
        )
        .map(ToOwned::to_owned),
        paused: is_paused,
        paused_by: crate::core::codec::amber::alpha::non_empty_clean_str(value, "paused_by")
            .map(ToOwned::to_owned),
        paused_reason: crate::core::codec::amber::alpha::non_empty_clean_str(
            value,
            "paused_reason",
        )
        .map(ToOwned::to_owned),
        paused_at_ms: obj.get("paused_at_ms").and_then(serde_json::Value::as_u64),
        active_batch_id,
        active_batch_prs,
        active_batch_is_bisect: is_active_bisect,
        active_batch,
        bisect_phase,
        bisect_root_batch_id,
        bisect,
        queue,
        metrics,
        policy,
        next_batch_preview,
        recent_events,
    })
}

/// Parse `GET /v1/merge-train/status` (or `/api/fleet/merge-train/status`) into a
/// fail-closed [`crate::core::MergeTrainStatusView`], preferring typed DTO deserialization
/// with graceful fallback for legacy flat queue rows.
#[must_use]
pub fn parse_merge_train_status_json(
    value: &serde_json::Value,
) -> Option<crate::core::MergeTrainStatusView> {
    let obj = value.as_object()?;
    let target_branch =
        crate::core::codec::amber::alpha::non_empty_clean_str(value, "target_branch")?.to_owned();
    let is_paused = obj.get("paused").and_then(serde_json::Value::as_bool)?;
    if obj.get("queue").is_some_and(|raw| !raw.is_array()) {
        return None;
    }
    if obj
        .get("metrics")
        .is_some_and(|raw| !raw.is_null() && !raw.is_object())
    {
        return None;
    }
    if let Ok(dto) =
        serde_json::from_value::<kiln_fleet_core::wire_types::MergeTrainStatusDto>(value.clone())
    {
        return parse_merge_train_from_dto(dto, obj, target_branch, is_paused);
    }
    parse_merge_train_legacy(value, obj, target_branch, is_paused)
}
