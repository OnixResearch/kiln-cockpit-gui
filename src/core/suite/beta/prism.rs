fn sample_watch_snapshot() -> crate::core::CockpitSnapshot {
    crate::core::CockpitSnapshot {
        machines: vec![crate::core::MachineRow {
            name: "aspen3".into(),
            health: "available".into(),
            drift_state: Some("in_sync".into()),
            ..crate::core::MachineRow::default()
        }],
        head_rv: 10,
        observed_at_ms: 1_000,
        dispatch_state: "running".into(),
        ..crate::core::CockpitSnapshot::default()
    }
}

fn multi_resource_delta_raw() -> String {
    let claim_payload = serde_json::json!({
        "identity": "clm-1",
        "scope": { "target": { "repository": "onixresearch/kiln" } },
        "holder": { "tool": "antigravity", "host": "aspen3" },
        "fence": 77,
        "purpose": "verify watch"
    })
    .to_string();
    let pause_payload = serde_json::json!({
        "Paused": { "reason": "kernel deploy", "since_ms": 1, "drain_deadline_ms": 2 }
    })
    .to_string();
    let drift_payload = serde_json::json!({
        "machine": "aspen3",
        "status": {
            "conditions": [
                { "kind": "ready", "status": "false", "reason": "rebooting" },
                { "kind": "degraded", "status": "true", "reason": "kernel switch" }
            ]
        },
        "drift": { "state": "degraded", "reason": "rebooting" }
    })
    .to_string();
    let fin_payload = serde_json::json!({
        "phase": {
            "phase": "finalizer_stuck",
            "stuck_key": "worktree_pruned",
            "last_error": "permission denied"
        },
        "pending": ["worktree_pruned"]
    })
    .to_string();
    serde_json::json!({
        "head_rv": 18,
        "events": [
            { "rv": 15, "kind": "added", "resource": "claim", "key": "clm-1", "payload_json": claim_payload },
            { "rv": 16, "kind": "modified", "resource": "machine_scheduling", "key": "aspen3", "payload_json": pause_payload },
            { "rv": 17, "kind": "modified", "resource": "machine_drift", "key": "aspen3", "payload_json": drift_payload },
            { "rv": 18, "kind": "added", "resource": "finalizer", "key": "att-9", "payload_json": fin_payload }
        ],
        "bookmark": { "rv": 19, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
    })
    .to_string()
}

#[test]
fn watch_bookmark_and_delta_batch_apply_in_place() {
    let mut snap = sample_watch_snapshot();
    let bm_raw = r#"{
        "head_rv": 14,
        "since_rv": 10,
        "events": [
            { "rv": 14, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
        ],
        "bookmark": { "rv": 14, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
    }"#;
    let Some(bm_batch) = crate::core::parse_watch_poll_batch(bm_raw) else {
        assert!(crate::core::parse_watch_poll_batch(bm_raw).is_some());
        return;
    };
    assert_eq!(
        crate::core::apply_watch_batch(&mut snap, 10, &bm_batch, 2_000),
        crate::core::DeltaApplyOutcome::Applied {
            cursor_rv: 14,
            deltas_applied: 0,
            bookmark_updated: true,
        }
    );
    assert_eq!(snap.head_rv, 14);
    assert_eq!(snap.observed_at_ms, 2_000);

    let delta_raw = multi_resource_delta_raw();
    let Some(delta_batch) = crate::core::parse_watch_poll_batch(&delta_raw) else {
        assert!(crate::core::parse_watch_poll_batch(&delta_raw).is_some());
        return;
    };
    assert_eq!(
        crate::core::apply_watch_batch(&mut snap, 14, &delta_batch, 3_000),
        crate::core::DeltaApplyOutcome::Applied {
            cursor_rv: 19,
            deltas_applied: 4,
            bookmark_updated: true,
        }
    );
    assert_eq!(snap.head_rv, 19);
    assert_eq!(snap.claims.len(), 1);
    assert_eq!(
        snap.claims.first().map(|c| c.scope.as_str()),
        Some("onixresearch/kiln")
    );
    assert_eq!(
        snap.machines
            .first()
            .and_then(|m| m.pause_reason.as_deref()),
        Some("kernel deploy")
    );
    assert_eq!(
        snap.machines.first().and_then(|m| m.drift_state.as_deref()),
        Some("degraded")
    );
    assert_eq!(
        snap.machines
            .first()
            .and_then(|m| m.drift_detail.as_deref()),
        Some("rebooting")
    );
    assert_eq!(snap.machines.first().map(|m| m.conditions.len()), Some(2));
    assert_eq!(snap.finalizers.len(), 1);
    assert_eq!(
        snap.finalizer_pending_keys.get("att-9"),
        Some(&vec!["worktree_pruned".to_owned()])
    );
}

#[test]
fn watch_cleanup_deltas_remove_claim_resume_and_finish_finalizer() {
    let mut snap = sample_watch_snapshot();
    let delta_raw = multi_resource_delta_raw();
    let Some(delta_batch) = crate::core::parse_watch_poll_batch(&delta_raw) else {
        assert!(crate::core::parse_watch_poll_batch(&delta_raw).is_some());
        return;
    };
    let applied = crate::core::apply_watch_batch(&mut snap, 10, &delta_batch, 3_000);
    assert!(matches!(
        applied,
        crate::core::DeltaApplyOutcome::Applied { cursor_rv: 19, .. }
    ));

    let terminal_fin = serde_json::json!({
        "phase": {
            "phase": "terminal",
            "outcome": "succeeded",
            "completed_ms": 3500,
            "force_cleared": true
        },
        "pending": []
    })
    .to_string();
    let cleanup_raw = serde_json::json!({
        "head_rv": 22,
        "events": [
            { "rv": 20, "kind": "deleted", "resource": "claim", "key": "clm-1" },
            { "rv": 21, "kind": "modified", "resource": "machine_scheduling", "key": "aspen3", "payload_json": "\"Active\"" },
            { "rv": 22, "kind": "modified", "resource": "finalizer", "key": "att-9", "payload_json": terminal_fin }
        ],
        "bookmark": { "rv": 22, "kind": "bookmark", "resource": "bookmark", "key": "bookmark" }
    })
    .to_string();
    let Some(cleanup_batch) = crate::core::parse_watch_poll_batch(&cleanup_raw) else {
        assert!(crate::core::parse_watch_poll_batch(&cleanup_raw).is_some());
        return;
    };
    assert_eq!(
        crate::core::apply_watch_batch(&mut snap, 19, &cleanup_batch, 4_000),
        crate::core::DeltaApplyOutcome::Applied {
            cursor_rv: 22,
            deltas_applied: 3,
            bookmark_updated: true,
        }
    );
    assert!(snap.claims.is_empty());
    assert_eq!(
        snap.machines
            .first()
            .and_then(|m| m.pause_reason.as_deref()),
        None
    );
    assert!(!snap.finalizer_pending_keys.contains_key("att-9"));
    assert_eq!(
        snap.finalizers.first().map(|f| f.phase.as_str()),
        Some("terminal")
    );
}

#[test]
fn watch_410_regression_and_unsupported_resource_trigger_resync() {
    let mut snap = sample_watch_snapshot();
    snap.head_rv = 22;

    let gone_raw = r#"{"code":"resync_required","current_head_rv":200}"#;
    let Some(gone_batch) = crate::core::parse_watch_poll_batch(gone_raw) else {
        assert!(crate::core::parse_watch_poll_batch(gone_raw).is_some());
        return;
    };
    assert!(matches!(
        crate::core::apply_watch_batch(&mut snap, 22, &gone_batch, 5_000),
        crate::core::DeltaApplyOutcome::FullResyncRequired { .. }
    ));
    assert_eq!(snap.head_rv, 22);

    let regressed = crate::core::WatchPollBatch {
        head_rv: 5,
        bookmark_rv: 5,
        events: Vec::new(),
        resync_required: false,
    };
    assert!(matches!(
        crate::core::apply_watch_batch(&mut snap, 22, &regressed, 5_000),
        crate::core::DeltaApplyOutcome::FullResyncRequired { .. }
    ));

    let unsupported = crate::core::WatchPollBatch {
        head_rv: 24,
        bookmark_rv: 24,
        events: vec![crate::core::WatchEventFrame {
            rv: 23,
            kind: "added".to_owned(),
            resource: "work".to_owned(),
            key: "wk-1".to_owned(),
            payload_json: None,
        }],
        resync_required: false,
    };
    assert!(matches!(
        crate::core::apply_watch_batch(&mut snap, 22, &unsupported, 5_000),
        crate::core::DeltaApplyOutcome::FullResyncRequired { .. }
    ));
    assert_eq!(snap.head_rv, 22);
}
