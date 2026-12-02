//! Merge-queue status, batch, bisect, policy, and event fixtures.

const QUEUED_PR_COUNT: usize = 10;

pub(super) fn build_merge_status(now_ms: u64) -> crate::core::MergeTrainStatusView {
    let active_entries = build_active_entries(now_ms);
    let mq_queue = build_queued_entries(now_ms);
    let bisect_left = active_entries.get(0..1).unwrap_or(&[]).to_vec();
    let bisect_right = active_entries.get(1..2).unwrap_or(&[]).to_vec();
    let deferred = mq_queue.get(0..1).unwrap_or(&[]).to_vec();
    crate::core::MergeTrainStatusView {
        schema_version: 2,
        repository: Some("onixresearch/kiln".to_owned()),
        target_branch: "dev".to_owned(),
        target_base_sha: Some("a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned()),
        paused: false,
        paused_by: None,
        paused_reason: None,
        paused_at_ms: None,
        active_batch_id: Some("batch-0196f8e2-speculative-09".to_owned()),
        active_batch_prs: vec![701, 702],
        active_batch_is_bisect: true,
        active_batch: Some(crate::core::MergeTrainActiveBatchView {
            batch_id: "batch-0196f8e2-speculative-09".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            base_sha: "a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned(),
            entries: active_entries,
            planned_at_ms: now_ms.saturating_sub(4 * 60 * 1_000),
            is_bisect_probe: true,
            conflict_iterations: 2,
        }),
        bisect_phase: Some("probing_left".to_owned()),
        bisect_root_batch_id: Some("batch-0196f8e2-root-07".to_owned()),
        bisect: Some(crate::core::MergeTrainBisectView {
            root_batch_id: "batch-0196f8e2-root-07".to_owned(),
            base_sha: "a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned(),
            phase: crate::core::MergeTrainBisectPhaseView::ProbingLeft {
                left: bisect_left,
                right: bisect_right,
            },
            deferred,
        }),
        queue: mq_queue,
        metrics: build_merge_metrics(),
        policy: Some(build_merge_policy()),
        next_batch_preview: Some(build_merge_preview()),
        recent_events: build_merge_events(now_ms),
    }
}

fn build_active_entries(now_ms: u64) -> Vec<crate::core::MergeTrainEntryView> {
    vec![
        crate::core::MergeTrainEntryView {
            position: 1,
            pr_number: 701,
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            head_sha: "1111aaaa2222bbbb3333cccc4444dddd".to_owned(),
            change_id: Some("kxyzmnpqrstu".to_owned()),
            author: "britton".to_owned(),
            reviewed: true,
            status: "testing".to_owned(),
            last_green_ms: now_ms.saturating_sub(25 * 60 * 1_000),
            enqueued_at_ms: now_ms.saturating_sub(15 * 60 * 1_000),
            touched_paths: vec![
                "crates/kiln-fleet/src/api.rs".to_owned(),
                "Cargo.lock".to_owned(),
            ],
            fifo_skips: 0,
        },
        crate::core::MergeTrainEntryView {
            position: 2,
            pr_number: 702,
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            head_sha: "2222bbbb3333cccc4444dddd5555eeee".to_owned(),
            change_id: Some("mnopqrstuvwx".to_owned()),
            author: "swarm-builder".to_owned(),
            reviewed: true,
            status: "testing".to_owned(),
            last_green_ms: now_ms.saturating_sub(6 * 3_600_000 + 20 * 60 * 1_000),
            enqueued_at_ms: now_ms.saturating_sub(12 * 60 * 1_000),
            touched_paths: vec![
                "crates/kiln-core/src/gating.rs".to_owned(),
                "Cargo.lock".to_owned(),
            ],
            fifo_skips: 0,
        },
    ]
}

fn build_queued_entries(now_ms: u64) -> Vec<crate::core::MergeTrainEntryView> {
    let mut mq_queue = Vec::with_capacity(QUEUED_PR_COUNT);
    for idx in 0..QUEUED_PR_COUNT {
        let idx_u64 = u64::try_from(idx).expect("idx fits u64");
        let pr = 705 + idx_u64;
        mq_queue.push(crate::core::MergeTrainEntryView {
            position: idx + 1,
            pr_number: pr,
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            head_sha: format!("{pr:08x}abcdef1234567890abcdef12"),
            change_id: Some(format!("chg{pr:04}vwxyz")),
            author: if idx % 2 == 0 {
                "britton".to_owned()
            } else {
                "agent-long-identifier-bot".to_owned()
            },
            reviewed: idx != 4,
            status: "queued".to_owned(),
            last_green_ms: now_ms.saturating_sub(match idx % 4 {
                0 => 15 * 60 * 1_000,
                1 => 6 * 3_600_000 + 30 * 60 * 1_000,
                2 => 7 * 3_600_000 + 45 * 60 * 1_000,
                _ => 9 * 3_600_000,
            }),
            enqueued_at_ms: now_ms.saturating_sub((10 - idx_u64) * 60 * 1_000),
            touched_paths: vec![
                if idx < 3 {
                    "crates/kiln-fleet/src/api.rs".to_owned()
                } else {
                    format!("crates/kiln-module-{idx}/src/lib.rs")
                },
                "Cargo.lock".to_owned(),
            ],
            fifo_skips: if idx == 1 {
                3
            } else if idx == 2 {
                1
            } else {
                0
            },
        });
    }
    mq_queue
}

fn build_merge_metrics() -> crate::core::MergeTrainMetricsView {
    crate::core::MergeTrainMetricsView {
        enqueued_total: 142,
        landed_total: 118,
        auto_dequeued_sync_total: 4,
        mechanical_autofix_total: 19,
        logic_kickback_total: 6,
        batch_ci_runs_total: 47,
        bisect_ejected_total: 3,
        interacting_pair_ejected_total: 1,
        target_drift_invalidations_total: 5,
        total_wait_ms: 48 * 60 * 1_000,
        conflict_iterations_total: 23,
        conflict_aware_reorders_total: 11,
    }
}

fn build_merge_policy() -> crate::core::MergeTrainPolicySummaryView {
    crate::core::MergeTrainPolicySummaryView {
        grouping_mode: "conflict_aware_disjoint".to_owned(),
        max_batch_size: 4,
        batch_wait_ms: 1_800_000,
        green_window_ms: 28_800_000,
        max_conflict_iterations: 3,
        max_fifo_skips: 3,
        allowlist_rules_count: 2,
        allowlist_rules: vec![
            crate::core::MergeTrainAllowlistRuleView {
                matcher: crate::core::MergeTrainPathMatchRuleView::Exact("Cargo.lock".to_owned()),
                regenerator_id: "cargo-generate-lockfile".to_owned(),
            },
            crate::core::MergeTrainAllowlistRuleView {
                matcher: crate::core::MergeTrainPathMatchRuleView::Prefix("generated/".to_owned()),
                regenerator_id: "codegen-sync".to_owned(),
            },
        ],
    }
}

fn build_merge_preview() -> crate::core::MergeTrainNextBatchPreviewView {
    crate::core::MergeTrainNextBatchPreviewView {
        planned_prs: vec![705, 708, 709],
        skipped_prs: vec![
            crate::core::MergeTrainSkippedPrPreviewView {
                pr_number: 706,
                overlapping_paths: vec!["crates/kiln-fleet/src/api.rs".to_owned()],
                overlapping_prs: vec![705],
                fifo_skips: 3,
                is_barrier: true,
            },
            crate::core::MergeTrainSkippedPrPreviewView {
                pr_number: 707,
                overlapping_paths: vec!["crates/kiln-fleet/src/api.rs".to_owned()],
                overlapping_prs: vec![705],
                fifo_skips: 1,
                is_barrier: false,
            },
        ],
        barrier_pr: Some(706),
        wait_remaining_ms: 9 * 60 * 1_000,
        flush_ready: false,
    }
}

fn build_merge_events(now_ms: u64) -> Vec<crate::core::MergeTrainEventView> {
    vec![
        crate::core::MergeTrainEventView {
            schema_version: 1,
            kind: "bisect_started".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            timestamp_ms: now_ms.saturating_sub(120_000),
            batch_id: Some("batch-0196f8e2-speculative-09".to_owned()),
            pr_numbers: vec![701, 702],
            landed_sha: None,
            base_sha: Some("a735b146".to_owned()),
            conflicts: vec![crate::core::MergeTrainConflictLocationView {
                path: "crates/kiln-fleet/src/api.rs".to_owned(),
                line: Some(412),
            }],
            actor: Some("kiln-merge-train".to_owned()),
            details: Some("Batch CI failed on integration test; bisecting left/right".to_owned()),
        },
        crate::core::MergeTrainEventView {
            schema_version: 1,
            kind: "batch_landed".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            timestamp_ms: now_ms.saturating_sub(600_000),
            batch_id: Some("batch-0196f8e2-speculative-08".to_owned()),
            pr_numbers: vec![698, 699, 700],
            landed_sha: Some("a735b1466dd6d301".to_owned()),
            base_sha: Some("99887766".to_owned()),
            conflicts: Vec::new(),
            actor: Some("britton".to_owned()),
            details: Some("CAS fast-forward succeeded with 0 mechanical retries".to_owned()),
        },
    ]
}
