//! Unit tests for Cairn sync responses, transport errors, VT byte mapping, and Cairn merging.

#[test]
fn projects_sync_cairns_response_parsing_and_notice() {
    let req_all = crate::core::build_projects_sync_cairns_request(None, false)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(req_all.repository, None);
    assert!(!req_all.include_incomplete);
    let req_scoped =
        crate::core::build_projects_sync_cairns_request(Some("  OnixResearch/kiln "), true)
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(req_scoped.repository.as_deref(), Some("onixresearch/kiln"));
    assert!(req_scoped.include_incomplete);
    assert!(crate::core::build_projects_sync_cairns_request(Some("invalid repo"), false).is_err());

    let raw = serde_json::json!({
        "summaries": [
            {
                "repository": "onixresearch/kiln",
                "imported": ["add-slurm-dag", "sync-cairns"],
                "skipped": ["already-tracked"],
                "failed": [],
                "total_scanned": 3,
                "imported_at_ms": 1_700_000_000_000u64
            }
        ],
        "total_imported": 2,
        "total_skipped": 1,
        "total_failed": 0
    });
    let parsed = crate::core::parse_projects_sync_cairns_response_json(&raw)
        .unwrap_or_else(|| unreachable!());
    assert_eq!(parsed.total_imported, 2);
    assert_eq!(parsed.total_skipped, 1);
    assert_eq!(parsed.total_failed, 0);
    assert_eq!(parsed.summaries.len(), 1);
    assert_eq!(
        crate::core::format_projects_sync_cairns_notice(&parsed),
        "Synced Cairns: +2 imported, 1 skipped"
    );

    let mut with_failures = parsed;
    with_failures.total_failed = 1;
    assert_eq!(
        crate::core::format_projects_sync_cairns_notice(&with_failures),
        "Synced Cairns: +2 imported, 1 skipped, 1 failed"
    );

    assert!(
        crate::core::parse_projects_sync_cairns_response_json(&serde_json::json!([])).is_none()
    );
    assert!(
        crate::core::parse_projects_sync_cairns_response_json(
            &serde_json::json!({ "summaries": [] })
        )
        .is_none()
    );
}

#[test]
fn transport_error_formatter_maps_tls_and_auth_failures_clearly() {
    let tls = crate::core::format_transport_error_message(
        "GET",
        "https://britton-desktop.bison-tailor.ts.net:9443/api/fleet/snapshot",
        "invalid peer certificate: UnknownIssuer",
    );
    assert!(tls.contains("TLS certificate not trusted"));
    assert!(tls.contains(crate::core::DEFAULT_REMOTE_URL));

    let unauth = crate::core::format_transport_error_message(
        "POST",
        "https://kiln.blr.dev/api/fleet/work/admit",
        "status code 401",
    );
    assert!(unauth.contains("401 Unauthorized"));
    assert!(unauth.contains("KILN_FLEET_TOKEN"));

    let forbidden = crate::core::format_transport_error_message(
        "POST",
        "https://kiln.blr.dev/api/fleet/dispatch/pause",
        "HTTP 403",
    );
    assert!(forbidden.contains("403 Forbidden"));

    let plain = crate::core::format_transport_error_message(
        "GET",
        "http://127.0.0.1:8095/v1/health",
        "refused",
    );
    assert_eq!(plain, "GET http://127.0.0.1:8095/v1/health: refused");
}

#[test]
fn maps_vt_bytes_including_space_ctrl_keys_and_nav_without_empty_text_error() {
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b"\x03"),
        Some(crate::core::WindowKeyOrText::Interrupt)
    );
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b" "),
        Some(crate::core::WindowKeyOrText::Keys(vec!["Space".to_owned()]))
    );
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b"\x01"),
        Some(crate::core::WindowKeyOrText::Keys(vec!["C-a".to_owned()]))
    );
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b"\x1a"),
        Some(crate::core::WindowKeyOrText::Keys(vec!["C-z".to_owned()]))
    );
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b"\x1b[Z"),
        Some(crate::core::WindowKeyOrText::Keys(vec!["BTab".to_owned()]))
    );
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b"\x1b[3~"),
        Some(crate::core::WindowKeyOrText::Keys(vec!["DC".to_owned()]))
    );
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b"\x1b[2~"),
        Some(crate::core::WindowKeyOrText::Keys(vec!["IC".to_owned()]))
    );
    assert_eq!(
        crate::core::map_vt_bytes_to_window_op(b"hello"),
        Some(crate::core::WindowKeyOrText::SendText("hello".to_owned()))
    );
    assert_eq!(crate::core::map_vt_bytes_to_window_op(b""), None);
    assert_eq!(crate::core::map_vt_bytes_to_window_op(&[0xff, 0xfe]), None);
}

#[test]
fn merges_active_and_archived_cairn_changes_deduplicating_by_repo_and_id() {
    let active = vec![crate::core::CairnChangeSummaryView {
        repository: "onixresearch/kiln".to_owned(),
        change_id: "active-one".to_owned(),
        stage: "ready".to_owned(),
        archived: false,
        ..crate::core::CairnChangeSummaryView::default()
    }];
    let archived = vec![
        crate::core::CairnChangeSummaryView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "active-one".to_owned(),
            stage: "archived".to_owned(),
            archived: true,
            ..crate::core::CairnChangeSummaryView::default()
        },
        crate::core::CairnChangeSummaryView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "old-archived".to_owned(),
            stage: "archived".to_owned(),
            archived: true,
            ..crate::core::CairnChangeSummaryView::default()
        },
    ];
    let merged = crate::core::merge_active_and_archived_cairn_changes(active, &archived);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged.first().map(|c| c.stage.as_str()), Some("ready"));
    assert_eq!(
        merged.get(1).map(|c| c.change_id.as_str()),
        Some("old-archived")
    );
}
