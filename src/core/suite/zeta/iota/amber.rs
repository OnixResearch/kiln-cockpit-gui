//! HTTP 409 conflict classification and CAS/tenant request DTO field checks.

#[test]
fn classifies_http_409_conflict_responses() {
    assert!(crate::core::classify_conflict_response(200, "{}").is_none());
    assert!(crate::core::classify_conflict_response(500, "{}").is_none());

    let fleet_cas = crate::core::classify_conflict_response(
        409,
        r#"{"code":"fleet_cas_conflict","current_rv":99}"#,
    )
    .unwrap_or_else(|| unreachable!());
    assert_eq!(fleet_cas.kind, crate::core::ConflictKind::FleetCas);
    assert_eq!(fleet_cas.current_rv, Some(99));
    assert!(fleet_cas.detail.contains("99"));

    let cairn_cas = crate::core::classify_conflict_response(
        409,
        r#"{"code":"cairn_cas_conflict","current_blake3":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}"#,
    )
    .unwrap_or_else(|| unreachable!());
    assert_eq!(cairn_cas.kind, crate::core::ConflictKind::CairnCas);
    assert!(cairn_cas.current_blake3.is_some());

    let pane_cas = crate::core::classify_conflict_response(
        409,
        r#"{"code":"pane_control_conflict","holder":"alice@example.com"}"#,
    )
    .unwrap_or_else(|| unreachable!());
    assert_eq!(pane_cas.kind, crate::core::ConflictKind::PaneControlLease);
    assert_eq!(pane_cas.holder.as_deref(), Some("alice@example.com"));
    assert!(pane_cas.detail.contains("@alice"));

    let generic =
        crate::core::classify_conflict_response(409, "conflict").unwrap_or_else(|| unreachable!());
    assert_eq!(generic.kind, crate::core::ConflictKind::Other);
}

#[test]
fn populates_cas_and_tenant_fields_on_request_dtos() {
    let work_id = "0123456789abcdef".repeat(4);
    let (_, prio) = crate::core::build_reprioritize_work_typed_cas(&work_id, 95, Some(42))
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(prio.expected_rv, Some(42));
    let enroll = crate::core::build_enroll_project_request_cas(
        "onixresearch/kiln",
        "kiln",
        None,
        "observed",
        Some(42),
    )
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(enroll.expected_rv, Some(42));
    let remove =
        crate::core::build_remove_project_request_cas("onixresearch/kiln", false, Some(42))
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(remove.expected_rv, Some(42));
    let digest = crate::core::compute_artifact_blake3("# Proposal\n");
    let art = crate::core::build_cairn_artifact_request_cas(
        "onixresearch/kiln",
        "add-multi-user",
        "proposal",
        "# Proposal\nUpdated",
        Some(digest.clone()),
    )
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(art.expected_blake3.as_deref(), Some(digest.as_str()));
    let admit_base = crate::core::build_admit_work_request(&crate::core::AdmitWorkSpec {
        repository: "onixresearch/kiln",
        title: "Fairness task",
        requested_outcome: "Done",
        priority: 50,
        permitted_paths: &[],
        is_interactive: true,
        budget_attempts: 2,
    })
    .unwrap_or_else(|_| unreachable!());
    let admit = crate::core::attach_tenant_to_work_request(admit_base, Some("Alice@Example.com"))
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        admit
            .tenant
            .as_ref()
            .map(kiln_fleet_core::wire_types::TenantId::as_str),
        Some("alice@example.com")
    );
}
