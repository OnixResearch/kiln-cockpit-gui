fn machine_conditions_snapshot_fixture() -> &'static str {
    r#"{
        "head_rv": 88,
        "machines": {
            "machines": [
                {
                    "machine": "aspen3",
                    "health": "available",
                    "draining": false,
                    "slots": { "omp": { "free": 2, "capacity": 4 } }
                }
            ]
        },
        "drift": {
            "aspen3": {
                "machine": "aspen3",
                "drift": {
                    "state": "drifted",
                    "expected_rev": "abcdef1234567890",
                    "observed_rev": "1111222233334444",
                    "expected_generation": 9,
                    "observed_generation": 8
                },
                "status": {
                    "machine": "aspen3",
                    "observed_generation": 8,
                    "conditions": [
                        { "kind": "ready", "status": "true", "observed_generation": 8, "reason": "all units active", "updated_ms": 100 },
                        { "kind": "synced", "status": "false", "observed_generation": 8, "reason": "generation mismatch", "updated_ms": 100 },
                        { "kind": "smoke_passed", "status": "unknown", "observed_generation": 8, "reason": "", "updated_ms": 100 },
                        { "kind": "degraded", "status": "false", "observed_generation": 8, "reason": "", "updated_ms": 100 }
                    ]
                }
            }
        },
        "claims": { "claims": [] },
        "work": { "ranked": [], "blocked": [] },
        "attempts": { "attempts": [] },
        "finalizers": {}
    }"#
}

#[test]
fn parses_reconcile_plan_summary_including_halt_and_finalizer_counts() {
    let plan_json = serde_json::json!({
        "observed_ms": 999,
        "dry_run": true,
        "drift_plan": {
            "actions": [
                { "acquire_deploy_claim": { "machine": "aspen3", "target_rev": "abc", "spec_generation": 2 } },
                { "halt_rollout": { "reason": { "degraded_hosts": { "hosts": ["aspen2"] } } } }
            ],
            "in_sync_hosts": ["aspen1"],
            "drifted_hosts": ["aspen3"],
            "degraded_hosts": ["aspen2"],
            "unknown_hosts": []
        },
        "finalizer_plan": {
            "actions": [
                { "execute_cleanup": { "attempt_id": "att-1", "key": "worktree_pruned", "attempt_number": 1 } }
            ],
            "terminating_attempts": 1,
            "stuck_attempts": 2
        }
    });

    let summary = crate::core::parse_reconcile_plan_json(&plan_json);
    assert_eq!(
        summary,
        Some(crate::core::ReconcilePlanSummary {
            dry_run: true,
            drift_action_count: 2,
            halted: true,
            halt_reason: Some("degraded hosts: aspen2".to_owned()),
            finalizer_action_count: 1,
            terminating_attempts: 1,
            stuck_attempts: 2,
            in_sync_count: 1,
            drifted_count: 1,
            degraded_count: 1,
        })
    );

    assert_eq!(
        crate::core::parse_reconcile_plan_json(&serde_json::json!({"ok": true})),
        None
    );
}

#[test]
fn machine_conditions_parse_format_tone_and_filter() {
    let raw = machine_conditions_snapshot_fixture();
    let Some(snap) = crate::core::parse_snapshot_json(raw, 5_000) else {
        assert!(crate::core::parse_snapshot_json(raw, 5_000).is_some());
        return;
    };
    let Some(m) = snap.machines.first() else {
        assert!(!snap.machines.is_empty());
        return;
    };
    assert_eq!(m.drift_state.as_deref(), Some("drifted"));
    assert_eq!(
        m.drift_detail.as_deref(),
        Some("rev 11112222->abcdef12 gen 8/9")
    );
    assert_eq!(m.conditions.len(), 4);

    let labels: Vec<String> = m
        .conditions
        .iter()
        .map(crate::core::format_condition_badge_label)
        .collect();
    assert_eq!(
        labels,
        vec!["READY=T", "SYNCED=F", "SMOKE_PASSED=?", "DEGRADED=F"]
    );

    let tones: Vec<crate::core::SignalTone> = m
        .conditions
        .iter()
        .map(crate::core::condition_signal_tone)
        .collect();
    assert_eq!(
        tones,
        vec![
            crate::core::SignalTone::Success,
            crate::core::SignalTone::Warning,
            crate::core::SignalTone::Queued,
            crate::core::SignalTone::Success
        ]
    );
    let degraded_true = crate::core::MachineConditionSummary {
        kind: "degraded".to_owned(),
        status: "true".to_owned(),
        observed_generation: Some(9),
        reason: "systemd failed".to_owned(),
    };
    assert_eq!(
        crate::core::condition_signal_tone(&degraded_true),
        crate::core::SignalTone::Danger
    );

    let summary = crate::core::format_machine_conditions_summary(&m.conditions);
    assert_eq!(
        summary,
        "ready=true, synced=false (generation mismatch), smoke_passed=unknown, degraded=false"
    );
    assert!(crate::core::machine_matches_filter(
        m,
        "generation mismatch"
    ));
    assert!(crate::core::machine_matches_filter(m, "smoke_passed"));
    assert!(!crate::core::machine_matches_filter(m, "nonexistent-host"));

    let plain = crate::core::format_plain_snapshot("http://127.0.0.1:8095", &snap);
    assert!(plain.contains("cond[ready=true, synced=false (generation mismatch)"));
}
