//! Unit tests for machine scheduling deltas, claim renew caps, URL normalization, and HTTP errors.

#[test]
fn machine_scheduling_delta_keeps_draining_synced_with_pause_and_resume() {
    let mut snap = crate::core::CockpitSnapshot {
        machines: vec![crate::core::MachineRow {
            name: "aspen3".to_owned(),
            health: "available".to_owned(),
            draining: false,
            pause_reason: None,
            ..crate::core::MachineRow::default()
        }],
        head_rv: 10,
        ..crate::core::CockpitSnapshot::default()
    };
    let pause_batch = crate::core::WatchPollBatch {
        head_rv: 11,
        bookmark_rv: 11,
        events: vec![crate::core::WatchEventFrame {
            rv: 11,
            kind: "modified".to_owned(),
            resource: "machine_scheduling".to_owned(),
            key: "aspen3".to_owned(),
            payload_json: Some(
                r#"{"Paused":{"reason":"kernel upgrade","since_ms":1,"drain_deadline_ms":2}}"#
                    .to_owned(),
            ),
        }],
        resync_required: false,
    };
    let pause_outcome = crate::core::apply_watch_batch(&mut snap, 10, &pause_batch, 1_000);
    assert!(matches!(
        pause_outcome,
        crate::core::DeltaApplyOutcome::Applied { cursor_rv: 11, .. }
    ));
    assert_eq!(
        snap.machines
            .first()
            .and_then(|m| m.pause_reason.as_deref()),
        Some("kernel upgrade")
    );
    assert_eq!(snap.machines.first().map(|m| m.draining), Some(true));

    let resume_batch = crate::core::WatchPollBatch {
        head_rv: 12,
        bookmark_rv: 12,
        events: vec![crate::core::WatchEventFrame {
            rv: 12,
            kind: "modified".to_owned(),
            resource: "machine_scheduling".to_owned(),
            key: "aspen3".to_owned(),
            payload_json: Some("\"Active\"".to_owned()),
        }],
        resync_required: false,
    };
    let resume_outcome = crate::core::apply_watch_batch(&mut snap, 11, &resume_batch, 2_000);
    assert!(matches!(
        resume_outcome,
        crate::core::DeltaApplyOutcome::Applied { cursor_rv: 12, .. }
    ));
    assert_eq!(
        snap.machines
            .first()
            .and_then(|m| m.pause_reason.as_deref()),
        None
    );
    assert_eq!(snap.machines.first().map(|m| m.draining), Some(false));
}

#[test]
fn claim_renew_minutes_respects_hardened_whole_machine_30m_cap() {
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope("britton-desktop system"),
        crate::core::CLAIM_WHOLE_MACHINE_RENEW_MINUTES
    );
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope("aspen3 SYSTEM"),
        crate::core::CLAIM_WHOLE_MACHINE_RENEW_MINUTES
    );
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope(
            "britton-desktop /nix/var/nix/profiles/mlx-fast"
        ),
        crate::core::CLAIM_RENEW_MINUTES
    );
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope("onixresearch/kiln ."),
        crate::core::CLAIM_RENEW_MINUTES
    );
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope("onixresearch/kiln system"),
        crate::core::CLAIM_RENEW_MINUTES
    );
    let auth = crate::core::suite::test_peer_admin_auth();
    let valid_claim_id = "0123456789abcdef".repeat(4);
    let renew_witness = crate::core::prove_claim_renew(
        &auth,
        &kiln_fleet_core::action_witnesses::ClaimRenewInput {
            identity: &valid_claim_id,
            fence: 4,
            is_open: true,
            expires_ms: Some(10_000),
            now_ms: 1_000,
            holder_host: Some("britton-desktop"),
        },
    )
    .unwrap_or_else(|_| unreachable!());
    let summary = crate::core::PendingMutation::RenewClaim {
        witness: renew_witness,
        scope: "britton-desktop system".to_owned(),
    }
    .summary();
    assert!(summary.contains("+30m"), "got {summary}");
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope("aspen3 ."),
        crate::core::CLAIM_WHOLE_MACHINE_RENEW_MINUTES
    );
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope("aspen3 whole"),
        crate::core::CLAIM_WHOLE_MACHINE_RENEW_MINUTES
    );
    assert_eq!(
        crate::core::claim_renew_minutes_for_scope("aspen3"),
        crate::core::CLAIM_WHOLE_MACHINE_RENEW_MINUTES
    );
}

#[test]
fn pass2_url_normalization_origin_and_api_prefix() {
    assert_eq!(
        crate::core::normalize_base_url(" https://kiln.blr.dev/// "),
        "https://kiln.blr.dev"
    );
    assert_eq!(
        crate::core::extract_origin("https://kiln.blr.dev/api/fleet/"),
        "https://kiln.blr.dev"
    );
    assert_eq!(
        crate::core::extract_origin("http://127.0.0.1:8095/"),
        "http://127.0.0.1:8095"
    );
    assert_eq!(
        crate::core::extract_origin("http://[::1]:8095/v1"),
        "http://[::1]:8095"
    );

    assert_eq!(crate::core::api_prefix("http://127.0.0.1:8095"), "/v1");
    assert_eq!(crate::core::api_prefix("http://127.0.0.1:8095/"), "/v1");
    assert_eq!(crate::core::api_prefix("http://localhost:8095"), "/v1");
    assert_eq!(crate::core::api_prefix("http://[::1]:8095"), "/v1");
    assert_eq!(
        crate::core::api_prefix("https://kiln.blr.dev"),
        "/api/fleet"
    );
    assert_eq!(
        crate::core::api_prefix("https://localhost.example.com"),
        "/api/fleet"
    );
    assert_eq!(
        crate::core::api_prefix("https://kiln.blr.dev/?next=127.0.0.1"),
        "/api/fleet"
    );
}

#[test]
fn pass2_server_error_detail_and_http_status_formatting() {
    assert_eq!(
        crate::core::extract_server_error_detail(
            r#"{"error":"pause reason is required","code":"fleet_body"}"#
        ),
        Some("pause reason is required [fleet_body]".to_owned())
    );
    assert_eq!(
        crate::core::extract_server_error_detail(r#"{"error":"unauthorized"}"#),
        Some("unauthorized".to_owned())
    );
    assert_eq!(
        crate::core::extract_server_error_detail("bad\x1b[31m\nplain"),
        Some("bad[31mplain".to_owned())
    );
    assert_eq!(crate::core::extract_server_error_detail("   "), None);

    let err_400 = crate::core::format_http_status_error(
        "POST",
        "http://127.0.0.1:8095/v1/machines/aspen3/pause",
        400,
        r#"{"error":"pause reason is required","code":"fleet_body"}"#,
    );
    assert!(err_400.contains("HTTP 400"));
    assert!(err_400.contains("pause reason is required [fleet_body]"));

    let err_401 = crate::core::format_http_status_error(
        "GET",
        "https://kiln.blr.dev/api/fleet/snapshot",
        401,
        r#"{"error":"unauthorized"}"#,
    );
    assert!(err_401.contains("HTTP 401"));
    assert!(err_401.contains("KILN_FLEET_TOKEN"));

    let err_403 = crate::core::format_http_status_error(
        "POST",
        "https://kiln.blr.dev/api/fleet/dispatch/pause",
        403,
        r#"{"error":"operator role required","code":"fleet_operator"}"#,
    );
    assert!(err_403.contains("HTTP 403"));
    assert!(err_403.contains("operator role required [fleet_operator]"));
}
