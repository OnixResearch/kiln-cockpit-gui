//! Pane control badge actions and viewer presence derivation tests.

fn sample_whoami(
    principal: &str,
    machine: &str,
    role: crate::core::TokenRole,
) -> kiln_fleet_core::wire_types::CallerWhoamiDto {
    let can_mutate = !matches!(role, crate::core::TokenRole::ReadOnly);
    let is_admin = matches!(role, crate::core::TokenRole::Admin);
    kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: principal.to_owned(),
        machine: machine.to_owned(),
        user_login: Some(principal.to_owned()),
        token_id: None,
        role,
        allowed_repos: if can_mutate {
            vec!["*".to_owned()]
        } else {
            vec![]
        },
        can_mutate_work: can_mutate,
        can_write_cairn: can_mutate,
        can_manage_projects: is_admin,
        can_control_panes: can_mutate,
        is_admin,
    }
}

#[test]
fn derives_pane_control_actions_for_unleased_and_leased_panes() {
    let alice_writer = sample_whoami(
        "alice@example.com",
        "laptop-a",
        crate::core::TokenRole::RepoWriter,
    );
    let bob_admin = sample_whoami(
        "bob@example.com",
        "desktop-b",
        crate::core::TokenRole::Admin,
    );
    let carol_ro = sample_whoami(
        "carol@example.com",
        "laptop-c",
        crate::core::TokenRole::ReadOnly,
    );

    let unleased = kiln_fleet_core::wire_types::PaneControlStateDto {
        machine: "aspen3".to_owned(),
        pane_id: "t2p".to_owned(),
        controller: None,
        controller_machine: None,
        fence: 0,
        expires_ms: None,
        observers: vec!["alice@example.com".to_owned()],
        observer_count: 1,
    };
    let ui_writer = crate::core::derive_pane_control_ui(Some(&unleased), Some(&alice_writer));
    assert_eq!(ui_writer.pill_label, "UNLEASED · 1 watching");
    assert!(ui_writer.show_acquire);
    assert!(!ui_writer.show_release);
    assert!(!ui_writer.show_takeover);

    let ui_ro = crate::core::derive_pane_control_ui(Some(&unleased), Some(&carol_ro));
    assert!(!ui_ro.show_acquire);
    assert!(!ui_ro.show_takeover);

    let leased = kiln_fleet_core::wire_types::PaneControlStateDto {
        machine: "aspen3".to_owned(),
        pane_id: "t2p".to_owned(),
        controller: Some("alice@example.com".to_owned()),
        controller_machine: Some("laptop-a".to_owned()),
        fence: 5,
        expires_ms: Some(9_999),
        observers: vec!["alice@example.com".to_owned(), "bob@example.com".to_owned()],
        observer_count: 2,
    };
    let ui_self = crate::core::derive_pane_control_ui(Some(&leased), Some(&alice_writer));
    assert_eq!(ui_self.pill_label, "CTRL: @alice · 2 watching");
    assert!(ui_self.is_controller);
    assert!(ui_self.show_release);
    assert!(!ui_self.show_acquire);

    let ui_other_admin = crate::core::derive_pane_control_ui(Some(&leased), Some(&bob_admin));
    assert!(!ui_other_admin.is_controller);
    assert!(ui_other_admin.show_takeover);
    assert!(!ui_other_admin.show_release);

    let ui_other_ro = crate::core::derive_pane_control_ui(Some(&leased), Some(&carol_ro));
    assert!(!ui_other_ro.show_takeover);
}

#[test]
fn derives_viewer_presence_for_panes_and_cairn_changes() {
    let alice_writer = sample_whoami(
        "alice@example.com",
        "laptop-a",
        crate::core::TokenRole::RepoWriter,
    );
    let presence = vec![
        kiln_fleet_core::wire_types::PresenceEntryDto {
            principal: "alice@example.com".to_owned(),
            machine_of_caller: "laptop-a".to_owned(),
            view: "panes".to_owned(),
            target_machine: Some("aspen3".to_owned()),
            pane_id: Some("t2p".to_owned()),
            repository: None,
            change_id: None,
            expires_ms: 9_999,
        },
        kiln_fleet_core::wire_types::PresenceEntryDto {
            principal: "bob@example.com".to_owned(),
            machine_of_caller: "desktop-b".to_owned(),
            view: "panes".to_owned(),
            target_machine: Some("aspen3".to_owned()),
            pane_id: Some("t2p".to_owned()),
            repository: None,
            change_id: None,
            expires_ms: 9_999,
        },
        kiln_fleet_core::wire_types::PresenceEntryDto {
            principal: "bob@example.com".to_owned(),
            machine_of_caller: "desktop-b".to_owned(),
            view: "cairn".to_owned(),
            target_machine: None,
            pane_id: None,
            repository: Some("onixresearch/kiln".to_owned()),
            change_id: Some("multi-user".to_owned()),
            expires_ms: 9_999,
        },
    ];
    let pane_viewers =
        crate::core::viewers_for_pane(&presence, "aspen3", "t2p", Some(&alice_writer));
    assert_eq!(pane_viewers, vec!["@bob".to_owned()]);
    assert_eq!(
        crate::core::format_viewing_indicator(&pane_viewers).as_deref(),
        Some("viewing: @bob")
    );
    let cairn_viewers = crate::core::viewers_for_cairn_change(
        &presence,
        "onixresearch/kiln",
        "multi-user",
        Some(&alice_writer),
    );
    assert_eq!(
        crate::core::format_viewing_indicator(&cairn_viewers).as_deref(),
        Some("viewing: @bob")
    );
    assert_eq!(crate::core::format_viewing_indicator(&[]), None);
}
