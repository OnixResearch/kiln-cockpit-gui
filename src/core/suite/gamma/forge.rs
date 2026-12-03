//! Work and window mutation payloads, summaries, negative checks, and hc targets.

#[test]
fn builds_work_and_window_mutation_payloads() {
    let valid_work_id = "0123456789abcdef".repeat(4);

    let admit = crate::core::build_admit_work_payload(&crate::core::AdmitWorkSpec {
        repository: "onixresearch/kiln",
        title: "fix-bug",
        requested_outcome: "Resolve crash",
        priority: 90,
        permitted_paths: &["src/".to_owned()],
        is_interactive: true,
        budget_attempts: 4,
    })
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(admit.get("priority"), Some(&serde_json::json!(90)));
    assert_eq!(admit.get("interactive"), Some(&serde_json::json!(true)));

    let (prio_path, prio_body) = crate::core::build_reprioritize_work_request(&valid_work_id, 90)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(prio_path, format!("/work/{valid_work_id}/priority"));
    assert_eq!(prio_body, serde_json::json!({ "priority": 90 }));

    let (reset_path, reset_body) = crate::core::build_reset_work_budget_request(&valid_work_id, 2)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(reset_path, format!("/work/{valid_work_id}/reset-budget"));
    assert_eq!(reset_body, serde_json::json!({ "add_attempts": 2 }));

    let (promote_path, promote_body) =
        crate::core::build_promote_work_fleet_request(&valid_work_id, true)
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(promote_path, format!("/work/{valid_work_id}/promote-fleet"));
    assert_eq!(promote_body, serde_json::json!({ "interactive": true }));

    let (cancel_path, cancel_body) =
        crate::core::build_cancel_work_request(&valid_work_id, "superseded")
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(cancel_path, format!("/work/{valid_work_id}/cancel"));
    assert_eq!(cancel_body, serde_json::json!({ "reason": "superseded" }));

    let (send_path, send_body) =
        crate::core::build_window_send_request("britton-desktop", "w1:p1", "ls\n")
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(send_path, "/machines/britton-desktop/windows/w1:p1/send");
    assert_eq!(send_body, serde_json::json!({ "text": "ls\n" }));

    let (keys_path, keys_body) =
        crate::core::build_window_keys_request("aspen3", "t2p", &["Escape".to_owned()])
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(keys_path, "/machines/aspen3/windows/t2p/keys");
    assert_eq!(keys_body, serde_json::json!({ "keys": ["Escape"] }));

    let (int_path, int_body) = crate::core::build_window_interrupt_request("aspen3", "t2p")
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(int_path, "/machines/aspen3/windows/t2p/interrupt");
    assert_eq!(int_body, serde_json::json!({}));
}

#[test]
fn summarizes_work_admit_reprioritize_and_budget_mutations() {
    let valid_work_id = "0123456789abcdef".repeat(4);
    let auth = crate::core::suite::test_peer_admin_auth();
    assert!(
        crate::core::PendingMutation::AdmitWork {
            witness: crate::core::prove_work_admit(
                &auth,
                &kiln_fleet_core::action_witnesses::WorkAdmitInput {
                    repository: "onixresearch/kiln",
                    is_enrolled_dispatchable: true,
                    title: "fix-bug",
                    priority: 90,
                    budget_attempts: 3,
                },
            )
            .unwrap_or_else(|_| unreachable!()),
            requested_outcome: "Resolve crash".to_owned(),
            permitted_paths: vec![],
            interactive: true,
        }
        .summary()
        .contains("ADMIT WORK")
    );
    assert!(
        crate::core::PendingMutation::ReprioritizeWork {
            witness: crate::core::prove_work_reprioritize(
                &auth,
                &valid_work_id,
                "onixresearch/kiln",
                50,
                90,
            )
            .unwrap_or_else(|_| unreachable!()),
            title: "t".to_owned(),
            expected_rv: None,
        }
        .summary()
        .contains("P90")
    );
    assert!(
        crate::core::PendingMutation::ResetWorkBudget {
            witness: crate::core::prove_work_budget_reset(
                &auth,
                &valid_work_id,
                "onixresearch/kiln",
                3,
                3
            )
            .unwrap_or_else(|_| unreachable!()),
            title: "t".to_owned(),
            add_attempts: 2,
        }
        .summary()
        .contains("+2")
    );
}

#[test]
fn summarizes_work_promote_and_cancel_mutations() {
    let valid_work_id = "0123456789abcdef".repeat(4);
    let auth = crate::core::suite::test_peer_admin_auth();
    assert!(
        crate::core::PendingMutation::PromoteWorkFleet {
            witness: crate::core::prove_work_promote_fleet(
                &auth,
                &valid_work_id,
                "onixresearch/kiln"
            )
            .unwrap_or_else(|_| unreachable!()),
            title: "t".to_owned(),
            interactive: true,
        }
        .summary()
        .contains("PROMOTE")
    );
    assert!(
        crate::core::PendingMutation::CancelWork {
            witness: crate::core::prove_work_cancel(&auth, &valid_work_id, "onixresearch/kiln")
                .unwrap_or_else(|_| unreachable!()),
            title: "t".to_owned(),
            reason: "done".to_owned(),
        }
        .summary()
        .contains("CANCEL")
    );
}

#[test]
fn summarizes_window_pending_mutations() {
    let auth = crate::core::suite::test_peer_admin_auth();
    assert!(
        crate::core::PendingMutation::SendWindowText {
            witness: crate::core::prove_pane_window_input(
                &auth,
                &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                    machine: "aspen3",
                    pane_id: "t2p",
                    current_holder: None,
                    now_ms: 1_000,
                    kind: crate::core::PaneInputKind::SendText,
                    text: Some("ls"),
                },
            )
            .unwrap_or_else(|_| unreachable!()),
        }
        .summary()
        .contains("SEND TEXT")
    );
    assert!(
        crate::core::PendingMutation::SendWindowKeys {
            witness: crate::core::prove_pane_window_input(
                &auth,
                &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                    machine: "aspen3",
                    pane_id: "t2p",
                    current_holder: None,
                    now_ms: 1_000,
                    kind: crate::core::PaneInputKind::SendKeys,
                    text: Some("Escape"),
                },
            )
            .unwrap_or_else(|_| unreachable!()),
            keys: vec!["Escape".to_owned()],
        }
        .summary()
        .contains("SEND KEYS")
    );
    assert!(
        crate::core::PendingMutation::InterruptWindow {
            witness: crate::core::prove_pane_window_input(
                &auth,
                &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                    machine: "aspen3",
                    pane_id: "t2p",
                    current_holder: None,
                    now_ms: 1_000,
                    kind: crate::core::PaneInputKind::Interrupt,
                    text: None,
                },
            )
            .unwrap_or_else(|_| unreachable!()),
        }
        .summary()
        .contains("INTERRUPT")
    );
}

#[test]
fn rejects_invalid_work_window_payloads_and_resolves_hc_targets() {
    let valid_work_id = "0123456789abcdef".repeat(4);

    assert!(crate::core::build_reprioritize_work_request("../bad", 50).is_err());
    assert!(crate::core::build_reprioritize_work_request("work-123", 50).is_err());
    assert!(crate::core::build_reprioritize_work_request(&valid_work_id, 0).is_err());
    assert!(crate::core::build_reprioritize_work_request(&valid_work_id, 256).is_err());
    assert!(crate::core::build_reset_work_budget_request(&valid_work_id, 0).is_err());
    assert!(crate::core::build_reset_work_budget_request(&valid_work_id, 11).is_err());
    assert!(crate::core::build_cancel_work_request(&valid_work_id, "   ").is_err());
    assert!(crate::core::build_window_send_request("bad host", "w1:p1", "hi").is_err());
    assert!(crate::core::build_window_send_request("host", "pane-1", "hi").is_err());
    assert!(crate::core::build_window_send_request("host", "w1:p1", "   ").is_err());
    assert!(crate::core::build_window_keys_request("host", "t2p", &[]).is_err());

    assert_eq!(
        crate::core::resolve_hc_target_address(
            "aspen3",
            Some("britton-desktop"),
            "pane-9",
            Some("hc://aspen3/term-1")
        ),
        "hc://aspen3/term-1"
    );
    assert_eq!(
        crate::core::resolve_hc_target_address(
            "britton-desktop",
            Some("britton-desktop"),
            "pane-1",
            None
        ),
        "pane-1"
    );
    assert_eq!(
        crate::core::resolve_hc_target_address("aspen3", Some("britton-desktop"), "pane-2", None),
        "aspen3/pane-2"
    );
    assert_eq!(
        crate::core::resolve_hc_target_address("aspen3", None, "pane-2", Some("  ")),
        "aspen3/pane-2"
    );
}
