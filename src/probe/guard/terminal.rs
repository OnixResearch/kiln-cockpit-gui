//! Illegal-mutation proofs for Live Panes, Rio terminal floor control, and HC profiles (P1-P3).

pub(super) fn verify_panes_and_rio_illegal_mutations() -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Panes)?;
    super::super::seed::attach_headless_rio(&mut app)?;
    let peer_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        None,
        vec!["*"],
        "britton-desktop",
    );
    let peer_auth = crate::core::CallerAuthContext::from_whoami(Some(&peer_whoami), true);
    verify_attempt_prompt_and_interrupt(&peer_auth);
    verify_rio_floor_lock(&mut app, peer_whoami);
    verify_hc_profile_refusals(&mut app);
    Ok(())
}

fn verify_attempt_prompt_and_interrupt(peer_auth: &crate::core::CallerAuthContext<'_>) {
    let tok_admin = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        Some("tok_adm"),
        vec!["*"],
        "laptop",
    );
    let tok_admin_auth = crate::core::CallerAuthContext::from_whoami(Some(&tok_admin), true);
    assert!(
        crate::core::prove_attempt_prompt(&tok_admin_auth, "att_1", "running", "agent-1", "hi")
            .is_err(),
        "P1: API-token Admin must not prove attempt prompt"
    );
    assert!(
        crate::core::prove_attempt_interrupt(&tok_admin_auth, "att_1", "running", "agent-1")
            .is_err(),
        "P1: API-token Admin must not prove attempt interrupt"
    );
    assert!(
        crate::core::prove_attempt_prompt(peer_auth, "att_1", "handoff_received", "agent-1", "hi",)
            .is_err(),
        "P1: handoff_received attempt must not prove prompt"
    );
    assert!(
        crate::core::prove_attempt_prompt(peer_auth, "att_1", "running", "   ", "hi").is_err(),
        "P1: empty agent_name must not prove prompt"
    );
    assert!(
        crate::core::prove_attempt_prompt(peer_auth, "att_1", "running", "agent-1", "   ").is_err(),
        "P1: empty nudge must not prove prompt"
    );
}

fn verify_rio_floor_lock(
    app: &mut crate::shell::CockpitApp,
    peer_whoami: kiln_fleet_core::wire_types::CallerWhoamiDto,
) {
    let now_ms = crate::client::unix_now_ms();
    app.snapshot.whoami = Some(peer_whoami);
    app.rio_interactive = true;
    app.pane_control = Some(kiln_fleet_core::wire_types::PaneControlStateDto {
        machine: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
        pane_id: "pane-00".to_owned(),
        controller: Some("other-operator@onix.dev".to_owned()),
        controller_machine: Some("other-box".to_owned()),
        expires_ms: Some(now_ms.saturating_add(120_000)),
        fence: 1,
        observers: Vec::new(),
        observer_count: 0,
    });
    let holder = app.current_pane_control_holder();
    let auth = app.caller_auth_context();
    for (kind, payload) in [
        (crate::core::PaneInputKind::SendText, Some("echo hi")),
        (crate::core::PaneInputKind::SendKeys, Some("C-c")),
        (crate::core::PaneInputKind::SendKeys, Some("Escape")),
        (crate::core::PaneInputKind::Interrupt, None),
        (crate::core::PaneInputKind::Paste, Some("clipboard")),
    ] {
        assert!(
            crate::core::prove_pane_window_input(
                &auth,
                &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                    machine: "aspen3-gpu-cluster-node-us-east-01",
                    pane_id: "pane-00",
                    current_holder: holder.as_ref(),
                    now_ms,
                    kind,
                    text: payload,
                },
            )
            .is_err(),
            "P2: Rio input {kind:?} must fail while another operator holds pane_control"
        );
    }
    app.rio_quick_send = "echo blocked".to_owned();
    for (msg, label) in [
        (
            crate::shell::Message::RioQuickSendSubmit,
            "RioQuickSendSubmit",
        ),
        (crate::shell::Message::RioSendCtrlC, "RioSendCtrlC"),
        (crate::shell::Message::RioSendEsc, "RioSendEsc"),
        (crate::shell::Message::RioInterruptPane, "RioInterruptPane"),
    ] {
        app.notice = None;
        super::super::engine::dispatch(app, msg);
        assert!(app.notice.is_some(), "P2: {label} must refuse");
    }
    for raw_key in [b"ls".as_slice(), b"\r".as_slice(), b"\x03".as_slice()] {
        app.notice = None;
        super::super::engine::dispatch(
            app,
            crate::shell::Message::RioAction(crate::tty::RioTerminalAction::KeyInput(
                raw_key.to_vec(),
            )),
        );
        assert!(
            app.notice.is_some(),
            "P2: Rio KeyInput ({raw_key:?}) must refuse when another operator holds floor"
        );
    }
}

fn verify_hc_profile_refusals(app: &mut crate::shell::CockpitApp) {
    let rw_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::RepoWriter,
        Some("tok_rw"),
        vec!["*"],
        "dev-box",
    );
    let rw_auth = crate::core::CallerAuthContext::from_whoami(Some(&rw_whoami), true);
    assert!(
        crate::core::prove_hc_connection_remove(&rw_auth, "hc-britton-local", true, "britton")
            .is_err(),
        "P3: non-admin must not remove another user's dynamic hc connection"
    );
    app.snapshot.whoami = Some(rw_whoami);
    app.pending = None;
    super::super::engine::dispatch(
        app,
        crate::shell::Message::RequestRemoveHcConnection(
            "hc-britton-local".to_owned(),
            "britton-desktop-local".to_owned(),
        ),
    );
    assert!(
        app.pending.is_none(),
        "P3: RequestRemoveHcConnection for another owner must not arm pending"
    );
    app.hc_register_form.label = "all".to_owned();
    super::super::engine::dispatch(app, crate::shell::Message::SubmitHcRegister);
    assert!(
        app.pending.is_none(),
        "P3: reserved label 'all' must not arm RegisterHcConnection"
    );
    app.hc_register_form.label.clear();
    super::super::engine::dispatch(app, crate::shell::Message::SubmitHcRegister);
    assert!(
        app.pending.is_none(),
        "P3: empty label must not arm RegisterHcConnection"
    );
}
