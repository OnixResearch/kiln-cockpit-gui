//! Decision parsing, sealed answer proofs, request building, and inbox urgency ordering.

fn auth(connected: bool, role: crate::core::TokenRole) -> crate::core::CallerAuthContext<'static> {
    crate::core::CallerAuthContext {
        connected,
        role,
        is_peer_operator: false,
        principal: "alice",
        machine: "britton-desktop",
        allowed_repos: &[],
    }
}

#[test]
fn decisions_parse_wrapped_bare_and_ledger_shapes() {
    let wrapped = serde_json::json!({"decisions": [
        {"identity": "d1", "attempt": "a1", "question": "Ship?", "raised_ms": 5, "answer": null},
        {"identity": "d2", "question": "Done", "answer": {"text": "ok", "by": "m", "at_ms": 9}},
        {"identity": "d3", "question": "Gone", "closed_ms": 7},
        {"question": "no id is skipped"},
        "not an object"
    ]});
    let rows = crate::core::upgrade::parse_decisions_json(&wrapped);
    let summary: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r.id.as_str(), r.status.as_str()))
        .collect();
    assert_eq!(
        summary,
        vec![("d1", "open"), ("d2", "answered"), ("d3", "closed")]
    );
    assert_eq!(
        rows.first().and_then(|r| r.attempt_id.as_deref()),
        Some("a1")
    );
    assert_eq!(rows.first().and_then(|r| r.created_ms), Some(5));
    let bare = serde_json::json!([{ "id": "x", "status": "OPEN", "options": ["yes", "no", 3],
        "machine": "aspen3", "created_ms": 1 }]);
    let rows = crate::core::upgrade::parse_decisions_json(&bare);
    let options = rows.first().map(|r| r.options.clone());
    assert_eq!(options, Some(vec!["yes".to_owned(), "no".to_owned()]));
    assert!(
        rows.first()
            .is_some_and(crate::core::upgrade::FleetDecisionRow::is_open)
    );
    let not_a_list = serde_json::json!({"decisions": 3});
    assert!(crate::core::upgrade::parse_decisions_json(&not_a_list).is_empty());
    assert!(crate::core::upgrade::parse_decisions_json(&serde_json::json!(null)).is_empty());
}

#[test]
fn sealed_answer_proof_accepts_valid_operator_input() -> Result<(), String> {
    let admin = auth(true, crate::core::TokenRole::Admin);
    let witness = crate::core::upgrade::prove_decision_answer(&admin, " d1 ", " ship it ")?;
    assert_eq!(witness.decision_id(), "d1");
    assert_eq!(witness.answer_text(), "ship it");
    assert_eq!(witness.actor(), Some("alice"));
    let (path, body) = crate::core::upgrade::build_answer_decision_request(&witness);
    assert_eq!(path, "/v1/decisions/d1/answer");
    assert_eq!(body, serde_json::json!({"text": "ship it"}));
    let max = "x".repeat(crate::core::upgrade::MAX_DECISION_ANSWER_BYTES);
    let writer = auth(true, crate::core::TokenRole::RepoWriter);
    assert!(crate::core::upgrade::prove_decision_answer(&writer, "d1", &max).is_ok());
    Ok(())
}

#[test]
fn sealed_answer_proof_rejects_unsafe_or_unauthorized_input() {
    let admin = auth(true, crate::core::TokenRole::Admin);
    let too_long = "x".repeat(crate::core::upgrade::MAX_DECISION_ANSWER_BYTES + 1);
    let long_id = "d".repeat(129);
    for (ctx, id, text) in [
        (auth(true, crate::core::TokenRole::ReadOnly), "d1", "yes"),
        (auth(false, crate::core::TokenRole::Admin), "d1", "yes"),
        (admin, "", "yes"),
        (admin, "../claims", "yes"),
        (admin, "d 1", "yes"),
        (admin, long_id.as_str(), "yes"),
        (admin, "d1", "   "),
        (admin, "d1", too_long.as_str()),
    ] {
        let proof = crate::core::upgrade::prove_decision_answer(&ctx, id, text);
        assert!(proof.is_err(), "{id:?} / {} bytes", text.len());
    }
}

fn decision(id: &str, created_ms: u64, status: &str) -> crate::core::upgrade::FleetDecisionRow {
    crate::core::upgrade::FleetDecisionRow {
        id: id.to_owned(),
        question: format!("q-{id}"),
        status: status.to_owned(),
        created_ms: Some(created_ms),
        ..Default::default()
    }
}

fn approval(id: &str, status: &str) -> crate::core::PrApprovalView {
    crate::core::PrApprovalView {
        approval_id: id.to_owned(),
        status: status.to_owned(),
        ..Default::default()
    }
}

#[test]
fn inbox_items_sort_by_urgency_kind_and_age() {
    let snap = crate::core::CockpitSnapshot {
        decisions: vec![
            decision("late", 20, "open"),
            decision("early", 10, "open"),
            decision("x", 1, "answered"),
        ],
        approvals: vec![approval("ap", "pending"), approval("ok", "approved")],
        finalizers: vec![crate::core::FinalizerRow {
            attempt: "fin".to_owned(),
            phase: "terminating".to_owned(),
            pending_count: 1,
            stuck_key: Some("pane".to_owned()),
            last_error: None,
        }],
        attempts: vec![crate::core::AttemptRow {
            attempt_id: "att".to_owned(),
            state: "blocked".to_owned(),
            ..Default::default()
        }],
        ..crate::core::CockpitSnapshot::default()
    };
    let items = crate::core::upgrade::build_inbox_items(&snap);
    let order: Vec<(
        &str,
        crate::core::upgrade::InboxUrgency,
        crate::core::upgrade::InboxItemKind,
    )> = items
        .iter()
        .map(|i| (i.id.as_str(), i.urgency, i.kind))
        .collect();
    let critical = crate::core::upgrade::InboxUrgency::Critical;
    let warning = crate::core::upgrade::InboxUrgency::Warning;
    assert_eq!(
        order,
        vec![
            (
                "early",
                critical,
                crate::core::upgrade::InboxItemKind::OpenDecision
            ),
            (
                "late",
                critical,
                crate::core::upgrade::InboxItemKind::OpenDecision
            ),
            (
                "ap",
                crate::core::upgrade::InboxUrgency::ActionNeeded,
                crate::core::upgrade::InboxItemKind::PendingApproval
            ),
            (
                "fin",
                warning,
                crate::core::upgrade::InboxItemKind::StuckFinalizer
            ),
            (
                "att",
                warning,
                crate::core::upgrade::InboxItemKind::BlockedAttempt
            ),
        ]
    );
    assert!(
        crate::core::upgrade::build_inbox_items(&crate::core::CockpitSnapshot::default())
            .is_empty()
    );
}

#[test]
fn undated_inbox_items_sort_after_dated_ones() {
    let mut undated = decision("undated", 0, "open");
    undated.created_ms = None;
    let snap = crate::core::CockpitSnapshot {
        decisions: vec![undated, decision("dated", 99, "open")],
        ..crate::core::CockpitSnapshot::default()
    };
    let ids: Vec<String> = crate::core::upgrade::build_inbox_items(&snap)
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(ids, vec!["dated", "undated"]);
}
