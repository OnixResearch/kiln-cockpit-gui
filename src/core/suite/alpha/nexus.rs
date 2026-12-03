#[test]
fn formats_live_policy_reload_mutation_summaries() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let reload_disk = crate::core::PendingMutation::ReloadConfig {
        witness: crate::core::prove_live_policy_reload(
            &auth,
            crate::core::LivePolicyReloadMode::ReloadDisk,
        )
        .unwrap_or_else(|_| unreachable!()),
        machine_slot: None,
        autonomous_reconcile: None,
        auto_remediate: None,
        reload_from_disk: true,
    };
    assert!(reload_disk.summary().contains("reload from disk"));

    let reload_inline = crate::core::PendingMutation::ReloadConfig {
        witness: crate::core::prove_live_policy_reload(
            &auth,
            crate::core::LivePolicyReloadMode::Reconcile,
        )
        .unwrap_or_else(|_| unreachable!()),
        machine_slot: Some(("aspen3".to_owned(), 6)),
        autonomous_reconcile: Some(true),
        auto_remediate: Some(false),
        reload_from_disk: false,
    };
    let inline_summary = reload_inline.summary();
    assert!(inline_summary.contains("aspen3"));
    assert!(inline_summary.contains("max_slots=6"));
    assert!(inline_summary.contains("autonomous_reconcile=true"));
    assert!(inline_summary.contains("auto_remediate=false"));

    let reload_noop = crate::core::PendingMutation::ReloadConfig {
        witness: crate::core::prove_live_policy_reload(
            &auth,
            crate::core::LivePolicyReloadMode::Remediate,
        )
        .unwrap_or_else(|_| unreachable!()),
        machine_slot: None,
        autonomous_reconcile: None,
        auto_remediate: None,
        reload_from_disk: false,
    };
    assert!(reload_noop.summary().contains("no-op"));
}

#[test]
fn formats_remediation_and_compute_scale_summaries_and_payload() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let apply_rem = crate::core::PendingMutation::ApplyRemediation {
        witness: crate::core::prove_remediation_apply(
            &auth,
            "onixresearch/kiln:cand-42:cargo-test",
        )
        .unwrap_or_else(|_| unreachable!()),
        repository: "onixresearch/kiln".to_owned(),
        branch: "main".to_owned(),
        revision: "0123456789abcdef0123456789".to_owned(),
        candidate_id: "cand-42".to_owned(),
        gate_name: "cargo-test".to_owned(),
        error_summary: "assertion failed in smoke test".to_owned(),
    };
    let rem_summary = apply_rem.summary();
    assert!(rem_summary.contains("APPLY REMEDIATION"));
    assert!(rem_summary.contains("onixresearch/kiln"));
    assert!(rem_summary.contains("cand-42"));
    assert!(rem_summary.contains("cargo-test"));

    let apply_scale = crate::core::PendingMutation::ApplyComputeScale {
        witness: crate::core::prove_compute_scale_apply(
            &auth,
            "nix-builders",
            kiln_fleet_core::autoscaler::ComputeProviderKind::MicroVmPool,
            false,
        )
        .unwrap_or_else(|_| unreachable!()),
        min_workers: 1,
        max_workers: 8,
        queue_depth: 6,
        active_workers: 1,
        idle_workers: 0,
        pressure_permille: 840,
    };
    let scale_summary = apply_scale.summary();
    assert!(scale_summary.contains("APPLY COMPUTE SCALE"));
    assert!(scale_summary.contains("nix-builders"));
    assert!(scale_summary.contains("1..=8"));
    assert!(scale_summary.contains("queue=6"));
    assert!(scale_summary.contains("pressure=84%"));

    let payload = crate::core::build_compute_scale_payload(&crate::core::ComputeScaleInput {
        pool_id: "nix-builders",
        provider: "micro_vm_pool",
        min_workers: 10,
        max_workers: 8,
        queue_depth: 4,
        active_workers: 2,
        idle_workers: 1,
        pressure_permille: 1_500,
    });
    assert_eq!(
        payload
            .pointer("/spec/min_workers")
            .and_then(serde_json::Value::as_u64),
        Some(8)
    );
    assert_eq!(
        payload
            .pointer("/observation/pressure_permille")
            .and_then(serde_json::Value::as_u64),
        Some(1_000)
    );
}

#[test]
fn force_clear_finalizer_request_and_negative_validation() {
    let (subpath, payload) =
        crate::core::build_force_clear_request("att-42", "worktree_pruned", "  verified clean  ")
            .unwrap_or_default();
    assert_eq!(subpath, "/finalizers/att-42/force-clear");
    assert_eq!(
        payload,
        serde_json::json!({
            "key": "worktree_pruned",
            "reason": "verified clean"
        })
    );

    assert!(crate::core::build_force_clear_request("", "worktree_pruned", "ok").is_err());
    assert!(crate::core::build_force_clear_request("att/bad", "worktree_pruned", "ok").is_err());
    assert!(crate::core::build_force_clear_request("att-42", "bogus_key", "ok").is_err());
    assert!(crate::core::build_force_clear_request("att-42", "worktree_pruned", "   ").is_err());
    assert!(
        crate::core::build_force_clear_request("att-42", "worktree_pruned", "line1\nline2")
            .is_err()
    );
    let too_long = "x".repeat(crate::core::MAX_FORCE_CLEAR_REASON_BYTES + 1);
    assert!(
        crate::core::build_force_clear_request("att-42", "worktree_pruned", &too_long).is_err()
    );
}

#[test]
fn force_clear_finalizer_summary_and_clearable_keys() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let mutation = crate::core::PendingMutation::ForceClearFinalizer {
        witness: crate::core::prove_finalizer_force_clear(
            &auth,
            &kiln_fleet_core::action_witnesses::FinalizerForceClearInput {
                attempt_id: "att-42",
                phase: "finalizer_stuck",
                pending: &["claim_released"],
                key: "claim_released",
                reason: "stale fence cleared",
            },
        )
        .unwrap_or_else(|_| unreachable!()),
    };
    let summary = mutation.summary();
    assert!(summary.contains("FORCE-CLEAR"));
    assert!(summary.contains("claim_released"));
    assert!(summary.contains("att-42"));
    assert!(summary.contains("stale fence cleared"));

    let mut pending_map = std::collections::BTreeMap::new();
    pending_map.insert(
        "att-stuck".to_owned(),
        vec!["claim_released".to_owned(), "worktree_pruned".to_owned()],
    );
    pending_map.insert("att-term".to_owned(), vec!["worktree_pruned".to_owned()]);
    let stuck_row = crate::core::FinalizerRow {
        attempt: "att-stuck".to_owned(),
        phase: "finalizer_stuck".to_owned(),
        pending_count: 2,
        stuck_key: Some("worktree_pruned".to_owned()),
        last_error: Some("dirty".to_owned()),
    };
    assert_eq!(
        crate::core::finalizer_clearable_keys(&stuck_row, &pending_map),
        vec!["worktree_pruned".to_owned(), "claim_released".to_owned()]
    );
    let term_row = crate::core::FinalizerRow {
        attempt: "att-term".to_owned(),
        phase: "terminal".to_owned(),
        pending_count: 0,
        stuck_key: None,
        last_error: None,
    };
    assert!(crate::core::finalizer_clearable_keys(&term_row, &pending_map).is_empty());
}
