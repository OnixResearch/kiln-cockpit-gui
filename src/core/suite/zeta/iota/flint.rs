//! Pane lease auto-renew triggers and live TTL pill countdown formatting tests.

fn sample_lease_whoami(
    principal: &str,
    machine: &str,
    role: crate::core::TokenRole,
) -> kiln_fleet_core::wire_types::CallerWhoamiDto {
    let is_admin = matches!(role, crate::core::TokenRole::Admin);
    kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: principal.to_owned(),
        machine: machine.to_owned(),
        user_login: Some(principal.to_owned()),
        token_id: None,
        role,
        allowed_repos: vec!["*".to_owned()],
        can_mutate_work: true,
        can_write_cairn: true,
        can_manage_projects: is_admin,
        can_control_panes: true,
        is_admin,
    }
}

fn sample_leased_pane(expires_ms: u64) -> kiln_fleet_core::wire_types::PaneControlStateDto {
    kiln_fleet_core::wire_types::PaneControlStateDto {
        machine: "aspen3".to_owned(),
        pane_id: "p1".to_owned(),
        controller: Some("alice@example.com".to_owned()),
        controller_machine: Some("laptop-a".to_owned()),
        fence: 4,
        expires_ms: Some(expires_ms),
        observers: vec!["alice@example.com".to_owned(), "bob@example.com".to_owned()],
        observer_count: 2,
    }
}

#[test]
fn formats_pane_lease_remaining_ttl_strings() {
    assert_eq!(
        crate::core::format_pane_lease_remaining(1_000_000 + 252_000, 1_000_000),
        "4m12s"
    );
    assert_eq!(
        crate::core::format_pane_lease_remaining(1_000_000 + 45_000, 1_000_000),
        "45s"
    );
    assert_eq!(
        crate::core::format_pane_lease_remaining(1_000_000, 1_000_000),
        "0s"
    );
    assert_eq!(
        crate::core::format_pane_lease_remaining(900_000, 1_000_000),
        "0s"
    );
    assert_eq!(
        crate::core::format_pane_lease_remaining(1_000_000 + 3_720_000, 1_000_000),
        "1h02m"
    );
}

#[test]
fn derives_live_ttl_pill_and_healthy_auto_renew_gate() {
    let alice = sample_lease_whoami(
        "alice@example.com",
        "laptop-a",
        crate::core::TokenRole::RepoWriter,
    );
    let now = 1_000_000;
    let leased_healthy = sample_leased_pane(now + 252_000);
    let ui_healthy =
        crate::core::derive_pane_control_ui_at(Some(&leased_healthy), Some(&alice), Some(now));
    assert_eq!(ui_healthy.pill_label, "CTRL: @alice (4m12s) · 2 watching");
    assert_eq!(ui_healthy.tone, crate::core::SignalTone::Success);
    assert!(ui_healthy.is_controller);
    assert!(!crate::core::should_auto_renew_pane_control(
        Some(&leased_healthy),
        Some(&alice),
        now,
        false
    ));
}

#[test]
fn triggers_auto_renew_when_due_and_blocks_guards() {
    let alice = sample_lease_whoami(
        "alice@example.com",
        "laptop-a",
        crate::core::TokenRole::RepoWriter,
    );
    let bob = sample_lease_whoami(
        "bob@example.com",
        "desktop-b",
        crate::core::TokenRole::Admin,
    );
    let now = 1_000_000;
    let leased_due = sample_leased_pane(now + 55_000);

    let ui_warn =
        crate::core::derive_pane_control_ui_at(Some(&leased_due), Some(&alice), Some(now));
    assert_eq!(ui_warn.pill_label, "CTRL: @alice (55s) · 2 watching");
    assert_eq!(ui_warn.tone, crate::core::SignalTone::Warning);
    assert!(crate::core::should_auto_renew_pane_control(
        Some(&leased_due),
        Some(&alice),
        now,
        false
    ));

    assert!(!crate::core::should_auto_renew_pane_control(
        Some(&leased_due),
        Some(&alice),
        now,
        true
    ));
    assert!(!crate::core::should_auto_renew_pane_control(
        Some(&leased_due),
        Some(&bob),
        now,
        false
    ));
    let leased_expired = sample_leased_pane(now);
    assert!(!crate::core::should_auto_renew_pane_control(
        Some(&leased_expired),
        Some(&alice),
        now,
        false
    ));
}
