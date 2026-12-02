#[test]
fn parses_remediation_plan_enqueue_escalate_and_cooldown() {
    let enqueue = serde_json::json!({
        "fingerprint": "blake3:abcd1234",
        "decision": {
            "outcome": "enqueue_repair_work",
            "fingerprint": "blake3:abcd1234",
            "repository": "onixresearch/kiln",
            "branch": "main",
            "revision": "rev1",
            "candidate_id": "cand1",
            "attempt_number": 1,
            "prompt_summary": "Fix Nix eval error in flake.nix",
            "priority_label": "high"
        }
    });
    assert_eq!(
        crate::core::parse_remediation_plan_json(&enqueue),
        Some(crate::core::RemediationPreview {
            fingerprint: "blake3:abcd1234".to_owned(),
            action: "enqueue_repair_work".to_owned(),
            reason: "attempt #1 (high): Fix Nix eval error in flake.nix".to_owned(),
        })
    );

    let escalate = serde_json::json!({
        "fingerprint": "blake3:deadbeef",
        "decision": {
            "outcome": "escalate_operator",
            "fingerprint": "blake3:deadbeef",
            "reason": "deploy guard degraded on aspen3",
            "attempts_exhausted": 3
        }
    });
    assert_eq!(
        crate::core::parse_remediation_plan_json(&escalate),
        Some(crate::core::RemediationPreview {
            fingerprint: "blake3:deadbeef".to_owned(),
            action: "escalate_operator".to_owned(),
            reason: "deploy guard degraded on aspen3 (attempts exhausted: 3)".to_owned(),
        })
    );

    let cooldown = serde_json::json!({
        "fingerprint": "blake3:1111",
        "decision": {
            "outcome": "defer_cooldown",
            "fingerprint": "blake3:1111",
            "retry_after_ms": 120_000
        }
    });
    assert_eq!(
        crate::core::parse_remediation_plan_json(&cooldown).map(|p| (p.action, p.reason)),
        Some((
            "defer_cooldown".to_owned(),
            "cooldown active (retry after 120s)".to_owned()
        ))
    );
}

#[test]
fn parses_remediation_plan_skip_disabled_and_rejects_malformed() {
    let duplicate = serde_json::json!({
        "fingerprint": "blake3:2222",
        "decision": {
            "outcome": "skip_active_duplicate",
            "fingerprint": "blake3:2222",
            "active_candidate_id": "cand-99"
        }
    });
    let dup_parsed = crate::core::parse_remediation_plan_json(&duplicate);
    assert!(dup_parsed.is_some());
    if let Some(p) = dup_parsed {
        assert_eq!(p.action, "skip_active_duplicate");
        assert!(p.reason.contains("cand-99"));
    }

    let branch_ineligible = serde_json::json!({
        "fingerprint": "blake3:3333",
        "decision": {
            "outcome": "branch_not_eligible",
            "branch": "wip/experiment"
        }
    });
    let branch_parsed = crate::core::parse_remediation_plan_json(&branch_ineligible);
    assert!(branch_parsed.is_some());
    if let Some(p) = branch_parsed {
        assert_eq!(p.action, "branch_not_eligible");
        assert!(p.reason.contains("wip/experiment"));
    }

    let disabled = serde_json::json!({
        "fingerprint": "blake3:4444",
        "decision": { "outcome": "disabled" }
    });
    assert!(
        crate::core::parse_remediation_plan_json(&disabled).is_some_and(|p| p.action == "disabled")
    );

    assert_eq!(
        crate::core::parse_remediation_plan_json(&serde_json::json!({})),
        None
    );
    assert_eq!(
        crate::core::parse_remediation_plan_json(
            &serde_json::json!({ "fingerprint": "fp", "decision": {} })
        ),
        None
    );
    assert_eq!(
        crate::core::parse_remediation_plan_json(&serde_json::json!({
            "fingerprint": "fp",
            "decision": { "outcome": "unknown_variant" }
        })),
        None
    );
    assert_eq!(
        crate::core::parse_remediation_plan_json(&serde_json::json!({
            "fingerprint": "",
            "decision": { "outcome": "disabled" }
        })),
        None
    );
}

#[test]
fn sanitizes_bearer_token_and_rejects_crlf_and_control_chars() {
    assert_eq!(
        crate::core::sanitize_bearer_token("  kiln_0123456789abcdef01234567  "),
        Some("kiln_0123456789abcdef01234567".to_owned())
    );
    assert_eq!(crate::core::sanitize_bearer_token(""), None);
    assert_eq!(crate::core::sanitize_bearer_token("   \t  "), None);
    assert_eq!(
        crate::core::sanitize_bearer_token("kiln_abc\r\nX-Injected: 1"),
        None
    );
    assert_eq!(crate::core::sanitize_bearer_token("kiln_abc\n"), None);
    assert_eq!(crate::core::sanitize_bearer_token("kiln_abc\x00def"), None);
    assert_eq!(crate::core::sanitize_bearer_token("kiln_abc def"), None);
}

#[test]
fn cockpit_snapshot_serde_defaults_backward_compatible() {
    let legacy_json = serde_json::json!({
        "machines": [],
        "claims": [],
        "work": [],
        "attempts": [],
        "panes": [],
        "dispatch_state": "running",
        "error": null,
        "observed_at_ms": 123,
        "head_rv": 7,
        "finalizers": [],
        "reconcile_plan": null
    });
    let decoded: Result<crate::core::CockpitSnapshot, _> = serde_json::from_value(legacy_json);
    assert!(decoded.is_ok());
    if let Ok(snap) = decoded {
        assert!(snap.tokens.is_empty());
        assert!(snap.approvals.is_empty());
        assert_eq!(snap.workload_identity, None);
    }
}

#[test]
fn parses_live_policy_json_envelope_and_direct() {
    let envelope = serde_json::json!({
        "policy": {
            "generation": 4,
            "autonomous_reconcile": true,
            "auto_remediate": false,
            "machine_slot_overrides": { "aspen3": 6, "aspen1": 2 },
            "tick_ms": 5_000,
            "updated_ms": 123_456
        }
    });
    let mut expected_overrides = std::collections::BTreeMap::new();
    expected_overrides.insert("aspen1".to_owned(), 2);
    expected_overrides.insert("aspen3".to_owned(), 6);
    assert_eq!(
        crate::core::parse_live_policy_json(&envelope),
        Some(crate::core::LivePolicyView {
            generation: 4,
            autonomous_reconcile: true,
            auto_remediate: false,
            machine_slot_overrides: expected_overrides,
        })
    );

    let direct = serde_json::json!({
        "generation": 0,
        "autonomous_reconcile": false,
        "auto_remediate": true
    });
    assert_eq!(
        crate::core::parse_live_policy_json(&direct),
        Some(crate::core::LivePolicyView {
            generation: 0,
            autonomous_reconcile: false,
            auto_remediate: true,
            machine_slot_overrides: std::collections::BTreeMap::new(),
        })
    );
}

#[test]
fn rejects_malformed_live_policy_json() {
    assert_eq!(
        crate::core::parse_live_policy_json(&serde_json::json!({})),
        None
    );
    assert_eq!(
        crate::core::parse_live_policy_json(&serde_json::json!({ "policy": "not-an-object" })),
        None
    );
    assert_eq!(
        crate::core::parse_live_policy_json(&serde_json::json!({
            "policy": { "generation": 1, "autonomous_reconcile": true }
        })),
        None
    );
    assert_eq!(
        crate::core::parse_live_policy_json(&serde_json::json!({
            "policy": {
                "generation": 1, "autonomous_reconcile": true,
                "auto_remediate": false, "machine_slot_overrides": { "aspen3": 999 }
            }
        })),
        None
    );
    assert_eq!(
        crate::core::parse_live_policy_json(&serde_json::json!({
            "policy": {
                "generation": 1, "autonomous_reconcile": true,
                "auto_remediate": false, "machine_slot_overrides": { "": 2 }
            }
        })),
        None
    );
    assert_eq!(
        crate::core::parse_live_policy_json(&serde_json::json!({
            "policy": {
                "generation": 1, "autonomous_reconcile": true,
                "auto_remediate": false, "machine_slot_overrides": ["bad"]
            }
        })),
        None
    );
}
