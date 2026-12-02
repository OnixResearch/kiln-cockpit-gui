//! Legacy merge-train queue row and metrics fallback parsers.

pub(crate) struct LegacyQueueContext<'a> {
    pub(crate) repository: Option<&'a str>,
    pub(crate) target_branch: &'a str,
    pub(crate) active_batch_prs: &'a [u64],
    pub(crate) is_active_bisect: bool,
    pub(crate) is_paused: bool,
}

pub(crate) fn explicit_queue_item_status(raw_item: &serde_json::Value) -> Option<&str> {
    crate::core::codec::amber::alpha::non_empty_clean_str(raw_item, "status").or_else(|| {
        raw_item.get("entry").and_then(|entry| {
            crate::core::codec::amber::alpha::non_empty_clean_str(entry, "status")
        })
    })
}

fn parse_legacy_queue_item(
    idx: usize,
    item: &serde_json::Value,
    ctx: &LegacyQueueContext<'_>,
) -> Option<crate::core::MergeTrainEntryView> {
    if !item.is_object() {
        return None;
    }
    if let Ok(queued) = serde_json::from_value::<
        kiln_fleet_core::wire_types::MergeTrainQueuedEntryDto,
    >(item.clone())
    {
        let pr_number = queued.entry.pr_number;
        let status = explicit_queue_item_status(item)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                crate::core::codec::beryl::alpha::derive_merge_train_entry_status(
                    pr_number,
                    ctx.active_batch_prs,
                    crate::core::codec::beryl::alpha::TrainStatusFlags {
                        is_active_bisect: ctx.is_active_bisect,
                        is_paused: ctx.is_paused,
                    },
                )
            });
        return Some(crate::core::MergeTrainEntryView {
            position: if queued.position > 0 {
                queued.position
            } else {
                idx + 1
            },
            pr_number,
            repository: crate::core::schema::clean_inline_text(&queued.entry.repository),
            target_branch: crate::core::schema::clean_inline_text(&queued.entry.target_branch),
            head_sha: crate::core::schema::clean_inline_text(&queued.entry.head_sha),
            change_id: crate::core::schema::clean_opt_string(queued.entry.change_id),
            author: crate::core::schema::clean_inline_text(&queued.entry.author),
            reviewed: queued.entry.reviewed,
            status,
            last_green_ms: queued.entry.last_green_ms,
            enqueued_at_ms: queued.entry.enqueued_at_ms,
            touched_paths: crate::core::codec::beryl::alpha::clean_touched_paths(
                queued.entry.touched_paths,
            ),
            fifo_skips: queued.entry.fifo_skips,
        });
    }
    let position = item
        .get("position")
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or(idx + 1);
    let inner = item.get("entry").filter(|v| v.is_object()).unwrap_or(item);
    let pr_number = inner.get("pr_number").and_then(serde_json::Value::as_u64)?;
    let derived = crate::core::codec::beryl::alpha::derive_merge_train_entry_status(
        pr_number,
        ctx.active_batch_prs,
        crate::core::codec::beryl::alpha::TrainStatusFlags {
            is_active_bisect: ctx.is_active_bisect,
            is_paused: ctx.is_paused,
        },
    );
    crate::core::codec::beryl::beta::parse_merge_train_entry_value(
        item,
        ctx.repository,
        ctx.target_branch,
        &derived,
        position,
    )
}

pub(crate) fn parse_legacy_queue_rows(
    raw_queue: Option<&serde_json::Value>,
    ctx: &LegacyQueueContext<'_>,
) -> Option<Vec<crate::core::MergeTrainEntryView>> {
    let Some(raw_queue) = raw_queue else {
        return Some(Vec::new());
    };
    let rows = raw_queue.as_array()?;
    let mut queue = Vec::with_capacity(rows.len());
    for (idx, item) in rows.iter().enumerate() {
        if let Some(entry) = parse_legacy_queue_item(idx, item, ctx) {
            queue.push(entry);
        }
    }
    Some(queue)
}

pub(crate) fn parse_legacy_metrics(
    raw_metrics: Option<&serde_json::Value>,
) -> Option<crate::core::MergeTrainMetricsView> {
    let Some(val) = raw_metrics.filter(|v| !v.is_null()) else {
        return Some(crate::core::MergeTrainMetricsView::default());
    };
    if let Ok(dto) =
        serde_json::from_value::<kiln_fleet_core::wire_types::MergeTrainMetricsDto>(val.clone())
    {
        return Some(crate::core::codec::beryl::alpha::merge_train_metrics_from_dto(dto));
    }
    let m = val.as_object()?;
    Some(crate::core::MergeTrainMetricsView {
        enqueued_total: crate::core::codec::beryl::alpha::metric_u64(m, "enqueued_total"),
        landed_total: crate::core::codec::beryl::alpha::metric_u64(m, "landed_total"),
        auto_dequeued_sync_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "auto_dequeued_sync_total",
        ),
        mechanical_autofix_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "mechanical_autofix_total",
        ),
        logic_kickback_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "logic_kickback_total",
        ),
        batch_ci_runs_total: crate::core::codec::beryl::alpha::metric_u64(m, "batch_ci_runs_total"),
        bisect_ejected_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "bisect_ejected_total",
        ),
        interacting_pair_ejected_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "interacting_pair_ejected_total",
        ),
        target_drift_invalidations_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "target_drift_invalidations_total",
        ),
        total_wait_ms: crate::core::codec::beryl::alpha::metric_u64(m, "total_wait_ms"),
        conflict_iterations_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "conflict_iterations_total",
        ),
        conflict_aware_reorders_total: crate::core::codec::beryl::alpha::metric_u64(
            m,
            "conflict_aware_reorders_total",
        ),
    })
}
