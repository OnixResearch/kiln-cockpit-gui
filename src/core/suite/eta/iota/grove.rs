//! Unit tests for rich and legacy merge train parsing, row projection, and path classification.

#[test]
fn parses_rich_merge_train_status_with_policy_preview_events_and_bisect() {
    let rich_json = super::knoll::sample_rich_merge_train_json();
    let parsed =
        crate::core::parse_merge_train_status_json(&rich_json).unwrap_or_else(|| unreachable!());
    assert_eq!(parsed.metrics.conflict_aware_reorders_total, 7);
    assert_eq!(
        parsed.active_batch.as_ref().map(|b| b.conflict_iterations),
        Some(2)
    );
    assert!(matches!(
        parsed.bisect.as_ref().map(|b| &b.phase),
        Some(crate::core::MergeTrainBisectPhaseView::PairProbeSecond {
            first_landed_sha,
            ..
        }) if first_landed_sha == "e4d1c2b3a4f50000"
    ));
    assert_eq!(parsed.bisect.as_ref().map(|b| b.deferred.len()), Some(1));
    assert_eq!(
        parsed.policy.as_ref().map(|p| p.allowlist_rules.len()),
        Some(3)
    );
    assert_eq!(
        parsed
            .next_batch_preview
            .as_ref()
            .and_then(|p| p.barrier_pr),
        Some(407)
    );
    assert_eq!(parsed.recent_events.len(), 1);
    assert_eq!(
        crate::core::format_merge_queue_sidebar_badge(Some(&parsed)),
        "BISECT"
    );
}

#[test]
fn projects_unified_merge_queue_rows_and_classifies_touched_paths() {
    let rich_json = super::knoll::sample_rich_merge_train_json();
    let parsed =
        crate::core::parse_merge_train_status_json(&rich_json).unwrap_or_else(|| unreachable!());
    let rows = crate::core::project_merge_queue_rows(&parsed);
    assert_eq!(rows.len(), 6);
    let pr401 = rows
        .iter()
        .find(|r| r.entry.pr_number == 401)
        .unwrap_or_else(|| unreachable!());
    assert!(pr401.will_unwind_on_eject);
    assert_eq!(pr401.kind, crate::core::MergeQueueRowKind::Bisecting);
    let pr400 = rows
        .iter()
        .find(|r| r.entry.pr_number == 400)
        .unwrap_or_else(|| unreachable!());
    assert!(pr400.will_unwind_on_eject);
    assert_eq!(pr400.kind, crate::core::MergeQueueRowKind::Deferred);
    let pr407 = rows
        .iter()
        .find(|r| r.entry.pr_number == 407)
        .unwrap_or_else(|| unreachable!());
    assert!(!pr407.will_unwind_on_eject);
    assert!(pr407.is_barrier);
    assert_eq!(pr407.kind, crate::core::MergeQueueRowKind::Barrier);
    assert_eq!(pr407.entry.fifo_skips, 3);

    let allowlist = &parsed
        .policy
        .as_ref()
        .unwrap_or_else(|| unreachable!())
        .allowlist_rules;
    let path_info =
        crate::core::classify_pr_touched_paths(407, &pr407.entry.touched_paths, &rows, allowlist);
    assert_eq!(path_info.len(), 3);
    let api_info = path_info.first().unwrap_or_else(|| unreachable!());
    assert_eq!(api_info.autofix_regenerator, None);
    assert_eq!(api_info.overlapping_prs, vec![401, 406]);
    let lock_info = path_info.get(1).unwrap_or_else(|| unreachable!());
    assert_eq!(lock_info.autofix_regenerator.as_deref(), Some("cargo-lock"));
    assert!(lock_info.overlapping_prs.is_empty());
    let yaml_info = path_info.get(2).unwrap_or_else(|| unreachable!());
    assert_eq!(yaml_info.autofix_regenerator.as_deref(), Some("yaml-lock"));
    let pr406 = rows
        .iter()
        .find(|r| r.entry.pr_number == 406)
        .unwrap_or_else(|| unreachable!());
    let pr406_paths =
        crate::core::classify_pr_touched_paths(406, &pr406.entry.touched_paths, &rows, allowlist);
    assert_eq!(
        pr406_paths
            .get(2)
            .and_then(|i| i.autofix_regenerator.as_deref()),
        Some("codegen")
    );
}

#[test]
fn parses_legacy_merge_train_status_and_embedded_snapshot() {
    let rich_json = super::knoll::sample_rich_merge_train_json();
    let legacy_json = serde_json::json!({
        "schema_version": 1,
        "repository": "onixresearch/kiln",
        "target_branch": "dev",
        "paused": false,
        "active_batch": {
            "batch_id": "mtb-legacy",
            "entries": [{ "pr_number": 501, "head_sha": "abcdef12", "author": "alice" }]
        },
        "queue": [],
        "metrics": { "landed_total": 3 }
    });
    let legacy =
        crate::core::parse_merge_train_status_json(&legacy_json).unwrap_or_else(|| unreachable!());
    assert!(legacy.policy.is_none());
    assert!(legacy.next_batch_preview.is_none());
    assert!(legacy.recent_events.is_empty());
    let legacy_rows = crate::core::project_merge_queue_rows(&legacy);
    assert_eq!(legacy_rows.len(), 1);
    assert_eq!(legacy_rows.first().map(|r| r.entry.pr_number), Some(501));
    assert_eq!(
        crate::core::format_merge_queue_sidebar_badge(Some(&legacy)),
        "1+0"
    );

    let snap_raw = serde_json::json!({
        "machines": [],
        "claims": [],
        "work": [],
        "attempts": [],
        "merge_train": rich_json,
    })
    .to_string();
    let snap =
        crate::core::parse_snapshot_json(&snap_raw, 25_000_000).unwrap_or_else(|| unreachable!());
    assert_eq!(
        snap.merge_train
            .as_ref()
            .map(|m| m.metrics.conflict_aware_reorders_total),
        Some(7)
    );
}
