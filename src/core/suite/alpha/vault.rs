#[test]
fn parses_autoscale_scale_up_and_apply_scale_down() {
    let scale_up = serde_json::json!({
        "decision": {
            "action": "scale_up",
            "pool_id": "nix-builders",
            "delta": 2,
            "current_workers": 1,
            "target_workers": 3,
            "estimated_hourly_cents": 300,
            "reason": "scaling up by 2 to 3 workers"
        }
    });
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&scale_up),
        Some(crate::core::AutoscaleDecisionView {
            pool_id: "nix-builders".to_owned(),
            action: "scale_up".to_owned(),
            delta: 2,
            current_workers: 1,
            target_workers: 3,
            reason: "scaling up by 2 to 3 workers".to_owned(),
        })
    );

    let apply_scale_down = serde_json::json!({
        "report": {
            "pool_id": "nix-builders",
            "provider": "micro_vm_pool",
            "applied": true,
            "provisioned": [],
            "retired": ["w-1", "w-2"],
            "decision": {
                "action": "scale_down",
                "pool_id": "nix-builders",
                "delta": 2,
                "current_workers": 3,
                "target_workers": 1,
                "estimated_hourly_cents": 100,
                "reason": "scaling down 2 idle workers to 1"
            }
        }
    });
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&apply_scale_down),
        Some(crate::core::AutoscaleDecisionView {
            pool_id: "nix-builders".to_owned(),
            action: "scale_down".to_owned(),
            delta: 2,
            current_workers: 3,
            target_workers: 1,
            reason: "scaling down 2 idle workers to 1".to_owned(),
        })
    );
}

#[test]
fn parses_autoscale_hold_cooldown_and_budget_capped() {
    let hold = serde_json::json!({
        "decision": {
            "action": "hold",
            "pool_id": "nix-builders",
            "current_workers": 2,
            "reason": "holding at 2 workers"
        }
    });
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&hold),
        Some(crate::core::AutoscaleDecisionView {
            pool_id: "nix-builders".to_owned(),
            action: "hold".to_owned(),
            delta: 0,
            current_workers: 2,
            target_workers: 2,
            reason: "holding at 2 workers".to_owned(),
        })
    );

    let cooldown = serde_json::json!({
        "decision": {
            "action": "cooldown_active",
            "pool_id": "nix-builders",
            "retry_after_ms": 20_000,
            "reason": "scale-up cooldown active"
        }
    });
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&cooldown),
        Some(crate::core::AutoscaleDecisionView {
            pool_id: "nix-builders".to_owned(),
            action: "cooldown_active".to_owned(),
            delta: 0,
            current_workers: 0,
            target_workers: 0,
            reason: "scale-up cooldown active".to_owned(),
        })
    );

    let budget_capped = serde_json::json!({
        "decision": {
            "action": "budget_capped",
            "pool_id": "nix-builders",
            "current_workers": 1,
            "max_affordable_workers": 1,
            "max_hourly_budget_cents": 100,
            "reason": "exceeds hourly budget ceiling"
        }
    });
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&budget_capped),
        Some(crate::core::AutoscaleDecisionView {
            pool_id: "nix-builders".to_owned(),
            action: "budget_capped".to_owned(),
            delta: 0,
            current_workers: 1,
            target_workers: 1,
            reason: "exceeds hourly budget ceiling".to_owned(),
        })
    );
}

#[test]
fn rejects_malformed_autoscale_decisions() {
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&serde_json::json!({})),
        None
    );
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&serde_json::json!({ "decision": "bad" })),
        None
    );
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&serde_json::json!({
            "decision": {
                "action": "unknown_action",
                "pool_id": "nix-builders",
                "reason": "nope"
            }
        })),
        None
    );
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&serde_json::json!({
            "decision": {
                "action": "scale_up",
                "pool_id": "nix-builders",
                "reason": "missing delta/workers"
            }
        })),
        None
    );
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&serde_json::json!({
            "decision": {
                "action": "cooldown_active",
                "pool_id": "nix-builders",
                "reason": "missing retry_after_ms"
            }
        })),
        None
    );
    assert_eq!(
        crate::core::parse_autoscale_decision_json(&serde_json::json!({
            "decision": {
                "action": "hold",
                "pool_id": "",
                "current_workers": 1,
                "reason": "empty pool"
            }
        })),
        None
    );
}
