fn unified_snapshot_fixture() -> &'static str {
    r#"{
        "head_rv": 42,
        "machines": {
            "machines": [
                {
                    "machine": "aspen3",
                    "health": "available",
                    "draining": true,
                    "pressure": { "cpu_permille": 350, "memory_permille": 610, "overloaded": false },
                    "slots": { "omp": { "free": 1, "capacity": 4 } },
                    "pause": { "Paused": { "reason": "deploying kernel", "since_ms": 1, "drain_deadline_ms": 2 } },
                    "taints": [{ "key": "gpu", "value": "rocm", "effect": "NoSchedule" }]
                },
                {
                    "machine": "aspen1",
                    "health": "available",
                    "draining": false,
                    "slots": { "omp": { "free": 2, "capacity": 2 } }
                }
            ]
        },
        "drift": {
            "aspen3": { "drift": { "state": "drifted" } },
            "aspen1": { "drift": { "state": "in_sync" } }
        },
        "claims": { "claims": [] },
        "work": { "ranked": [], "blocked": [] },
        "attempts": {
            "attempts": [{
                "attempt": "att-1",
                "repository": "onixresearch/kiln",
                "phase": "running",
                "fence": 9,
                "session": { "machine": "aspen1", "agent_name": "eco", "kind": "omp" }
            }]
        },
        "finalizers": {
            "att-2": {
                "phase": {
                    "phase": "finalizer_stuck",
                    "stuck_key": "worktree_pruned",
                    "last_error": "dirty tree"
                },
                "pending": ["worktree_pruned"]
            }
        }
    }"#
}

#[test]
fn freshness_guard_blocks_stale_and_unobserved_snapshots() {
    assert!(crate::core::check_freshness(0, 10_000).is_err());
    assert_eq!(crate::core::check_freshness(10_000, 25_000), Ok(15_000));
    assert!(crate::core::check_freshness(10_000, 45_000).is_err());
}

#[test]
fn parses_machines_claims_work_and_osc7501_pane_status() {
    let m = serde_json::json!({
        "machines": [{
            "machine": "aspen3",
            "health": "available",
            "draining": false,
            "pressure": { "cpu_permille": 297, "memory_permille": 643, "overloaded": false },
            "slots": { "omp": { "free": 2, "capacity": 2 } }
        }]
    });
    let rows = crate::core::parse_machines_json(&m);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.first().and_then(|r| r.cpu_pct), Some(29));
    assert_eq!(rows.first().map(|r| r.free_slots), Some(2));

    let pane = "build output\x1b]7501;state=blocked:kind=permission:app=omp:msg=QXBwcm92ZT8=\x1b\\";
    assert_eq!(
        crate::core::summarize_pane_osc7501(pane),
        Some("OSC 7501: omp:blocked/permission (Approve?)".to_owned())
    );
    assert_eq!(
        crate::core::summarize_pane_osc7501("\x1b]7501;state=working:msg=YQpi\x1b\\"),
        None
    );
    let resume_pane = "\x1b]7577;pid=1234:time=1700000000:argv=Y2xhdWRl,LS1yZXN1bWU=,YWJj:mac=1111111111111111111111111111111111111111111111111111111111111111\x1b\\";
    assert_eq!(
        crate::core::summarize_pane_osc7501(resume_pane),
        Some("OSC 7577: resume claude".to_owned())
    );
}

#[test]
fn offline_egglog_verifier_proves_equivalence_and_catches_merge_drift() {
    let ok_wf =
        crate::core::verify_egglog_offline(crate::core::SAMPLE_EGGLOG_WORKFLOW).unwrap_or_default();
    assert!(ok_wf.contains("\"verified\""));

    let ok_merge =
        crate::core::verify_egglog_offline(crate::core::SAMPLE_EGGLOG_MERGE).unwrap_or_default();
    assert!(ok_merge.contains("\"verified\""));

    let bad_merge = crate::core::verify_egglog_offline(
        r#"{"mode":"semantic_merge","base":{"a":1},"variant_a":{"a":2},"variant_b":{"a":1},"candidate":{"a":1}}"#,
    )
    .unwrap_or_default();
    assert!(bad_merge.contains("\"counterexample\""));
}

#[test]
fn gauge_animator_eases_at_60fps_and_settles_to_zero_idle() {
    let mut anim = crate::core::GaugeAnimator::default();
    let initial = vec![crate::core::MachineRow {
        name: "aspen3".into(),
        cpu_pct: Some(10),
        mem_pct: Some(50),
        ..crate::core::MachineRow::default()
    }];
    anim.set_targets(&initial);
    assert!(!anim.is_animating());

    let updated = vec![crate::core::MachineRow {
        name: "aspen3".into(),
        cpu_pct: Some(80),
        mem_pct: Some(50),
        ..crate::core::MachineRow::default()
    }];
    anim.set_targets(&updated);
    assert!(anim.is_animating());
    anim.step(crate::core::TARGET_FRAME_SECS);
    let mid = anim.display("aspen3", "cpu", 80);
    assert!(mid > 10.0);
    assert!(mid < 80.0);

    for _ in 0..40 {
        anim.step(crate::core::TARGET_FRAME_SECS);
    }
    assert!(!anim.is_animating());
    assert!((anim.display("aspen3", "cpu", 80) - 80.0).abs() < 0.01);
}

#[test]
fn parses_unified_snapshot_drift_pause_taints_slots_and_finalizers() {
    let snap = crate::core::parse_snapshot_json(unified_snapshot_fixture(), 12_345);
    assert!(snap.is_some());
    let Some(snap) = snap else {
        return;
    };
    assert_eq!(snap.head_rv, 42);
    assert_eq!(snap.observed_at_ms, 12_345);
    assert_eq!(snap.machines.len(), 2);
    assert_eq!(snap.attempts.len(), 1);
    assert_eq!(snap.finalizers.len(), 1);

    let Some(aspen3) = snap.machines.first() else {
        return;
    };
    assert_eq!(aspen3.name, "aspen3");
    assert_eq!(aspen3.drift_state.as_deref(), Some("drifted"));
    assert_eq!(aspen3.pause_reason.as_deref(), Some("deploying kernel"));
    assert_eq!(aspen3.taint_count, 1);
    assert_eq!(aspen3.free_slots, 1);
    assert_eq!(aspen3.cap_slots, 4);

    let Some(aspen1) = snap.machines.get(1) else {
        return;
    };
    assert_eq!(aspen1.drift_state.as_deref(), Some("in_sync"));
    assert_eq!(aspen1.pause_reason, None);
    assert_eq!(aspen1.taint_count, 0);

    let Some(fin) = snap.finalizers.first() else {
        return;
    };
    assert_eq!(fin.attempt, "att-2");
    assert_eq!(fin.phase, "finalizer_stuck");
    assert_eq!(fin.pending_count, 1);
    assert_eq!(fin.stuck_key.as_deref(), Some("worktree_pruned"));
    assert_eq!(fin.last_error.as_deref(), Some("dirty tree"));

    let auth = crate::core::suite::test_peer_admin_auth();
    let pause_witness =
        crate::core::prove_machine_pause(&auth, "aspen3", &[], &std::collections::BTreeSet::new())
            .unwrap_or_else(|_| unreachable!());
    let pause_msg = crate::core::PendingMutation::PauseMachine {
        witness: pause_witness,
        reason: "maintenance".to_owned(),
    };
    assert!(pause_msg.summary().contains("PAUSE host 'aspen3'"));
}

#[test]
fn parses_watch_batches_and_410_resync_required() {
    let unchanged_raw = r#"{"head_rv":42,"events":[]}"#;
    let unchanged = crate::core::parse_watch_poll_batch(unchanged_raw);
    assert!(unchanged.is_some());
    if let Some(batch) = unchanged {
        assert!(!batch.resync_required);
        assert_eq!(batch.head_rv, 42);
        assert_eq!(batch.bookmark_rv, 42);
        assert!(batch.events.is_empty());
    }

    let delta_raw = r#"{"head_rv":43,"events":[{"rv":43,"kind":"modified","resource":"machine_scheduling","key":"aspen3","payload_json":"\"Active\""}]}"#;
    let delta = crate::core::parse_watch_poll_batch(delta_raw);
    assert!(delta.is_some());
    if let Some(batch) = delta {
        assert!(!batch.resync_required);
        assert_eq!(batch.head_rv, 43);
        assert_eq!(batch.events.len(), 1);
        assert_eq!(
            batch.events.first().and_then(|e| e.payload_json.as_deref()),
            Some("\"Active\"")
        );
    }

    let gone_raw = r#"{"code":"resync_required","current_head_rv":99}"#;
    let gone = crate::core::parse_watch_poll_batch(gone_raw);
    assert!(gone.is_some());
    if let Some(batch) = gone {
        assert!(batch.resync_required);
        assert_eq!(batch.head_rv, 99);
    }
}
