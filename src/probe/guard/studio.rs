//! Role matrix (G1) and Egglog remote verifier (E1) illegal-mutation checks.

pub(super) fn verify_role_matrix_and_header(
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<(), String> {
    let role_cases: Vec<(&str, Option<kiln_fleet_core::wire_types::CallerWhoamiDto>)> = vec![
        (
            "read-only",
            Some(super::make_whoami(
                kiln_fleet_core::tokens::TokenRole::ReadOnly,
                Some("tok_ro"),
                vec!["*"],
                "audit-box",
            )),
        ),
        (
            "pr-author",
            Some(super::make_whoami(
                kiln_fleet_core::tokens::TokenRole::PrAuthor,
                Some("tok_pr"),
                vec!["*"],
                "pr-box",
            )),
        ),
        (
            "repo-writer-wild",
            Some(super::make_whoami(
                kiln_fleet_core::tokens::TokenRole::RepoWriter,
                Some("tok_rw"),
                vec!["*"],
                "dev-box",
            )),
        ),
        (
            "repo-writer-narrow",
            Some(super::make_whoami(
                kiln_fleet_core::tokens::TokenRole::RepoWriter,
                Some("tok_rw_narrow"),
                vec!["onixresearch/only-this"],
                "dev-box",
            )),
        ),
        (
            "admin-token",
            Some(super::make_whoami(
                kiln_fleet_core::tokens::TokenRole::Admin,
                Some("tok_admin_non_peer"),
                vec!["*"],
                "admin-laptop",
            )),
        ),
        ("whoami-none", None),
    ];
    for (label, whoami) in &role_cases {
        verify_single_role_case(label, whoami, tags, violations)?;
    }
    Ok(())
}

fn verify_single_role_case(
    label: &str,
    whoami: &Option<kiln_fleet_core::wire_types::CallerWhoamiDto>,
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Machines)?;
    app.snapshot.whoami.clone_from(whoami);
    let auth = app.caller_auth_context();
    assert!(
        crate::core::prove_dispatch_toggle(&auth, "running", true).is_err(),
        "G1: role={label} must not prove DispatchPause"
    );
    let peer_auth = crate::core::CallerAuthContext {
        connected: true,
        role: kiln_fleet_core::tokens::TokenRole::Admin,
        is_peer_operator: true,
        principal: "britton",
        machine: "britton-desktop",
        allowed_repos: &[],
    };
    assert!(
        crate::core::prove_dispatch_toggle(&peer_auth, "unreachable", true).is_err(),
        "G1: toggling dispatch when state is unreachable must fail"
    );
    assert!(
        crate::core::prove_dispatch_toggle(&peer_auth, "unknown", false).is_err(),
        "G1: toggling dispatch when state is unknown must fail"
    );
    let tabs_to_render: &[crate::core::CockpitTab] =
        if label == "read-only" || label == "admin-token" {
            &super::super::matrix::ALL_TABS
        } else {
            &[
                crate::core::CockpitTab::Machines,
                crate::core::CockpitTab::Claims,
                crate::core::CockpitTab::Work,
                crate::core::CockpitTab::MergeQueue,
                crate::core::CockpitTab::Panes,
                crate::core::CockpitTab::Cairn,
            ]
        };
    for &tab in tabs_to_render {
        super::super::engine::dispatch(&mut app, crate::shell::Message::SelectTab(tab));
        for is_dark in [false, true] {
            app.dark_mode = is_dark;
            for vp in [
                iced::Size::new(800.0, 600.0),
                iced::Size::new(1532.0, 966.0),
            ] {
                let ctx = format!(
                    "witness-matrix role={label} tab={} dark={is_dark} {}x{}",
                    tab.as_str(),
                    vp.width as u32,
                    vp.height as u32
                );
                super::super::matrix::push_violations(
                    violations,
                    super::super::engine::verify::inspect_app_view(&app, vp, tags, &ctx),
                );
            }
        }
    }
    Ok(())
}

pub(super) fn verify_egglog_illegal_mutations(
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Egglog)?;
    app.url = "http://127.0.0.1:8095".to_owned();
    app.egglog_inflight = false;
    super::super::engine::dispatch(&mut app, crate::shell::Message::RunEgglogRemote);
    assert!(
        !app.egglog_inflight,
        "E1: local /v1 endpoint must never launch remote egglog proof"
    );
    app.url = "https://kiln.blr.dev".to_owned();
    app.egglog_editor = Some(iced::widget::text_editor::Content::new());
    super::super::engine::dispatch(&mut app, crate::shell::Message::RunEgglogRemote);
    assert!(
        !app.egglog_inflight,
        "E1: empty egglog editor must never launch remote egglog proof"
    );
    for is_dark in [false, true] {
        app.dark_mode = is_dark;
        for vp in [
            iced::Size::new(800.0, 600.0),
            iced::Size::new(1532.0, 966.0),
        ] {
            super::super::matrix::push_violations(
                violations,
                super::super::engine::verify::inspect_app_view(
                    &app,
                    vp,
                    tags,
                    &format!(
                        "witness-egglog dark={is_dark} {}x{}",
                        vp.width as u32, vp.height as u32
                    ),
                ),
            );
        }
    }
    Ok(())
}
