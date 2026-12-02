//! Unit tests for green freshness thresholds, actor resolution, and merge train validators.

#[test]
fn green_freshness_thresholds_and_actor_resolution() {
    let now_ms = 28_800_000;
    let window = crate::core::DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS;

    let fresh = crate::core::compute_green_freshness(now_ms - 3 * 3_600_000, now_ms, window);
    assert_eq!(fresh.tone, crate::core::SignalTone::Success);
    assert!(!fresh.expired);
    assert!(fresh.bar_pct < 75.0);

    let warn = crate::core::compute_green_freshness(now_ms - 7 * 3_600_000, now_ms, window);
    assert_eq!(warn.tone, crate::core::SignalTone::Warning);
    assert!(!warn.expired);
    assert!(warn.bar_pct >= 75.0);
    assert!(warn.bar_pct < 90.0);

    let danger =
        crate::core::compute_green_freshness(now_ms - (8 * 3_600_000 - 900_000), now_ms, window);
    assert_eq!(danger.tone, crate::core::SignalTone::Danger);
    assert!(!danger.expired);
    assert!(danger.bar_pct >= 90.0);

    let stale = crate::core::compute_green_freshness(0, now_ms, window);
    assert_eq!(stale.tone, crate::core::SignalTone::Danger);
    assert!(stale.expired);

    assert_eq!(crate::core::resolve_actor_label(None), None);
    let whoami = kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "alice-operator".to_owned(),
        machine: "aspen3".to_owned(),
        user_login: Some("alice".to_owned()),
        token_id: Some("tok-1".to_owned()),
        role: crate::core::TokenRole::Admin,
        allowed_repos: vec!["*".to_owned()],
        can_mutate_work: true,
        can_write_cairn: true,
        can_manage_projects: true,
        can_control_panes: true,
        is_admin: true,
    };
    assert_eq!(
        crate::core::resolve_actor_label(Some(&whoami)).as_deref(),
        Some("alice-operator")
    );
}

#[test]
fn merge_train_dequeue_flush_reorder_and_enqueue_form_validators() {
    assert!(crate::core::normalize_merge_train_dequeue_reason("   ").is_err());
    assert_eq!(
        crate::core::normalize_merge_train_dequeue_reason("  flaky test  ")
            .ok()
            .as_deref(),
        Some("flaky test")
    );
    assert_eq!(
        crate::core::build_merge_train_flush_request(Some("alice-operator"))
            .actor
            .as_deref(),
        Some("alice-operator")
    );
    assert!(crate::core::build_merge_train_reorder_payload(407, 1, Some("alice")).is_ok());
    assert!(crate::core::build_merge_train_reorder_payload(407, 0, Some("alice")).is_err());

    let mut form = crate::core::MergeTrainEnqueueForm {
        pr_number: "412".to_owned(),
        repository: "onixresearch/kiln".to_owned(),
        target_branch: "main".to_owned(),
        head_sha: "deadbeef1234".to_owned(),
        change_id: String::new(),
        author: "alice".to_owned(),
        reviewed: true,
        touched_paths: "src/lib.rs, Cargo.lock".to_owned(),
    };
    let auth = crate::core::suite::test_peer_admin_auth();
    let mt = crate::core::MergeTrainStatusView {
        repository: Some("onixresearch/kiln".to_owned()),
        target_branch: "dev".to_owned(),
        ..crate::core::MergeTrainStatusView::default()
    };
    assert!(
        crate::core::validate_merge_train_enqueue_form(
            &auth,
            Some(&mt),
            &form,
            Some("alice"),
            10_000
        )
        .is_err()
    );
    form.target_branch = "dev".to_owned();
    let ok_mut = crate::core::validate_merge_train_enqueue_form(
        &auth,
        Some(&mt),
        &form,
        Some("alice"),
        10_000,
    )
    .unwrap_or_else(|_| unreachable!());
    assert!(matches!(
        ok_mut,
        crate::core::PendingMutation::MergeTrainEnqueue {
            ref witness,
            ref touched_paths,
            ..
        } if witness.as_inner().pr_number == 412
            && touched_paths == &vec!["src/lib.rs".to_owned(), "Cargo.lock".to_owned()]
    ));
}
