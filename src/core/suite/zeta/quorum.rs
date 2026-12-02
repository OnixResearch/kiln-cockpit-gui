//! Wire response DTO handling, attempt lifecycle classification, and whoami RBAC badges.

#[test]
fn omits_raw_terminal_title_and_classifies_attempt_lifecycle() {
    let payload = serde_json::json!({
        "windows": [{
            "pane_id": "t2p",
            "workspace_id": "ws-1",
            "tab_id": "tab-1",
            "agent_status": "working",
            "terminal_title": "SECRET RAW TITLE",
            "terminal_title_stripped": "safe stripped title",
            "scroll": {
                "offset_from_bottom": 3,
                "max_offset_from_bottom": 50,
                "viewport_rows": 24
            }
        }]
    });
    let metas = crate::core::parse_windows_meta_json("aspen3", &payload);
    assert_eq!(metas.len(), 1);
    let meta = metas.first().unwrap_or_else(|| unreachable!());
    assert_eq!(meta.terminal_title, None);
    assert_eq!(
        meta.terminal_title_stripped.as_deref(),
        Some("safe stripped title")
    );

    for terminal_state in [
        "terminal",
        "verified",
        "blocked",
        "failed",
        "cancelled",
        "superseded",
    ] {
        let row = crate::core::AttemptRow {
            state: terminal_state.to_owned(),
            ..crate::core::AttemptRow::default()
        };
        assert!(
            !crate::core::is_attempt_active(&row),
            "expected state '{terminal_state}' to be inactive"
        );
    }
    for active_or_legacy in ["active", "claimed", "executing", "verifying", ""] {
        let row = crate::core::AttemptRow {
            state: active_or_legacy.to_owned(),
            ..crate::core::AttemptRow::default()
        };
        assert!(
            crate::core::is_attempt_active(&row),
            "expected state '{active_or_legacy}' to be active"
        );
    }
}

#[test]
fn parses_serialized_merge_train_status_dto() {
    let dto = kiln_fleet_core::wire_types::MergeTrainStatusDto {
        schema_version: 1,
        repository: Some("onixresearch/kiln".to_owned()),
        target_branch: "dev".to_owned(),
        target_base_sha: Some("deadbeef".to_owned()),
        paused: true,
        paused_by: Some("brittonr".to_owned()),
        paused_reason: Some("deploy window".to_owned()),
        paused_at_ms: Some(1234),
        active_batch: None,
        bisect: None,
        queue: vec![kiln_fleet_core::wire_types::MergeTrainQueuedEntryDto {
            position: 1,
            entry: kiln_fleet_core::wire_types::MergeTrainEntryDto {
                pr_number: 77,
                repository: "onixresearch/kiln".to_owned(),
                target_branch: "dev".to_owned(),
                head_sha: "cafebabe".to_owned(),
                change_id: Some("typed-wire".to_owned()),
                author: "brittonr".to_owned(),
                reviewed: true,
                last_green_ms: 100,
                enqueued_at_ms: 101,
                touched_paths: Vec::new(),
                fifo_skips: 0,
            },
        }],
        metrics: kiln_fleet_core::wire_types::MergeTrainMetricsDto {
            enqueued_total: 9,
            landed_total: 4,
            ..kiln_fleet_core::wire_types::MergeTrainMetricsDto::default()
        },
        policy: None,
        next_batch_preview: None,
        recent_events: Vec::new(),
    };
    let encoded = serde_json::to_value(&dto).unwrap_or_else(|_| unreachable!());
    let parsed =
        crate::core::parse_merge_train_status_json(&encoded).unwrap_or_else(|| unreachable!());
    assert!(parsed.paused);
    assert_eq!(parsed.queue.len(), 1);
    assert_eq!(parsed.queue.first().map(|e| e.pr_number), Some(77));
    assert_eq!(
        parsed.queue.first().map(|e| e.status.as_str()),
        Some("paused")
    );
    assert_eq!(parsed.metrics.enqueued_total, 9);
    assert_eq!(parsed.metrics.landed_total, 4);
}

#[test]
fn formats_admin_whoami_badge_and_roundtrips_json() {
    let admin = kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "alice@example.com".to_owned(),
        machine: "dev-laptop".to_owned(),
        user_login: Some("alice@example.com".to_owned()),
        token_id: None,
        role: crate::core::TokenRole::Admin,
        allowed_repos: vec!["*".to_owned()],
        can_mutate_work: true,
        can_write_cairn: true,
        can_manage_projects: true,
        can_control_panes: true,
        is_admin: true,
    };
    let (label, tone) = crate::core::format_whoami_badge(&admin);
    assert_eq!(label, "alice@example.com · ADMIN");
    assert_eq!(tone, crate::core::SignalTone::Info);
    let admin_perms = crate::core::CallerPermissions::from_whoami(Some(&admin));
    assert!(admin_perms.can_mutate_work);
    assert!(admin_perms.can_write_cairn);
    assert!(admin_perms.can_manage_projects);
    assert!(admin_perms.can_control_panes);
    assert!(admin_perms.is_admin);
    assert!(!admin_perms.is_read_only());

    let encoded = serde_json::to_value(&admin).unwrap_or_else(|_| unreachable!());
    assert_eq!(crate::core::parse_whoami_json(&encoded), Some(admin));
    assert!(crate::core::parse_whoami_json(&serde_json::json!({"bad": true})).is_none());
}

#[test]
fn enforces_read_only_and_legacy_whoami_permissions() {
    let ro = kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: String::new(),
        machine: String::new(),
        user_login: None,
        token_id: Some("tok-ro".to_owned()),
        role: crate::core::TokenRole::ReadOnly,
        allowed_repos: vec!["onixresearch/kiln".to_owned()],
        can_mutate_work: false,
        can_write_cairn: false,
        can_manage_projects: false,
        can_control_panes: false,
        is_admin: false,
    };
    let (ro_label, ro_tone) = crate::core::format_whoami_badge(&ro);
    assert_eq!(ro_label, "READ_ONLY");
    assert_eq!(ro_tone, crate::core::SignalTone::Queued);
    let ro_perms = crate::core::CallerPermissions::from_whoami(Some(&ro));
    assert!(ro_perms.is_read_only());
    assert!(!ro_perms.can_mutate_work);
    assert!(!ro_perms.can_write_cairn);
    assert!(!ro_perms.can_manage_projects);
    assert!(!ro_perms.can_control_panes);
    assert!(!ro_perms.is_admin);

    let legacy = crate::core::CallerPermissions::from_whoami(None);
    assert!(!legacy.is_read_only());
    assert!(legacy.can_mutate_work);
}
