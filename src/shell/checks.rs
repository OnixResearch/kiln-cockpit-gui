//! Pass 34 regression unit tests for `CockpitApp` keyboard, inflight, and Egglog guards.

fn make_cockpit(url: &str, tab: crate::core::CockpitTab) -> crate::shell::CockpitApp {
    let mut modules = crate::core::CockpitModuleConfig::default();
    if tab == crate::core::CockpitTab::Egglog {
        modules.toggle(crate::core::CockpitTab::Egglog);
    }
    let (mut app, _) = crate::shell::CockpitApp::new(url.to_owned(), modules, tab);
    app.loading = false;
    app
}

fn make_headless_rio(sample_output: &str) -> Result<crate::tty::HcRioSession, String> {
    crate::tty::HcRioSession::new_headless_http_snapshot(&crate::tty::HeadlessSnapshotSpec {
        machine: "aspen3",
        pane_id: "t1",
        connection_id: "all",
        cols: 80,
        rows: 24,
        sample_output,
    })
}

#[test]
fn keyboard_shortcuts_respect_rio_focus_and_reject_alt_and_altgr() -> Result<(), String> {
    let mut app = make_cockpit(
        crate::core::DEFAULT_LOCAL_URL,
        crate::core::CockpitTab::Panes,
    );
    app.filter = "aspen3".to_owned();
    app.rio_session = Some(make_headless_rio("hi\r\n")?);
    app.rio_interactive = true;
    app.rio_focused = true;

    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("d".into()),
        iced::keyboard::Modifiers::CTRL,
    )));
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("m".into()),
        iced::keyboard::Modifiers::CTRL,
    )));
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("1".into()),
        iced::keyboard::Modifiers::CTRL,
    )));
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
    )));
    assert!(app.dark_mode, "Carbon-Obsidian dark mode is the default");
    assert!(!app.modules_drawer_open);
    assert_eq!(app.tab, crate::core::CockpitTab::Panes);
    assert_eq!(app.filter, "aspen3");

    app.rio_focused = false;
    for mods in [
        iced::keyboard::Modifiers::ALT,
        iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::ALT,
        iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT,
    ] {
        drop(app.update(crate::shell::Message::KeyPressed(
            iced::keyboard::Key::Character("d".into()),
            mods,
        )));
        drop(app.update(crate::shell::Message::KeyPressed(
            iced::keyboard::Key::Character("m".into()),
            mods,
        )));
        assert!(app.dark_mode, "mods {mods:?} must not toggle dark_mode");
        assert!(
            !app.modules_drawer_open,
            "mods {mods:?} must not toggle modules_drawer"
        );
    }

    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("d".into()),
        iced::keyboard::Modifiers::CTRL,
    )));
    assert!(!app.dark_mode, "Ctrl+D toggles from dark to light mode");
    drop(app.update(crate::shell::Message::ToggleTheme));
    assert!(app.dark_mode, "ToggleTheme toggles back to dark mode");
    let prev_tab = app.tab;
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
        iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT,
    )));
    assert_ne!(app.tab, prev_tab);
    Ok(())
}

#[test]
fn single_key_digits_switch_tabs_matching_sidebar_indices() -> Result<(), String> {
    let mut app = make_cockpit(
        crate::core::DEFAULT_LOCAL_URL,
        crate::core::CockpitTab::Factory,
    );
    let expected = [
        ("1", crate::core::CockpitTab::Factory),
        ("2", crate::core::CockpitTab::Machines),
        ("3", crate::core::CockpitTab::Inbox),
        ("4", crate::core::CockpitTab::Claims),
        ("5", crate::core::CockpitTab::Work),
        ("6", crate::core::CockpitTab::MergeQueue),
        ("7", crate::core::CockpitTab::Panes),
        ("8", crate::core::CockpitTab::Cairn),
        ("9", crate::core::CockpitTab::Editor),
    ];
    for (digit, tab) in expected {
        drop(app.update(crate::shell::Message::KeyPressed(
            iced::keyboard::Key::Character(digit.into()),
            iced::keyboard::Modifiers::empty(),
        )));
        assert_eq!(app.tab, tab, "plain key '{digit}' must jump to {tab:?}");
    }
    // From Editor (9), plain '1' jumps back to Factory unless import box is open.
    app.editor_import_open = true;
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("1".into()),
        iced::keyboard::Modifiers::empty(),
    )));
    assert_eq!(
        app.tab,
        crate::core::CockpitTab::Editor,
        "import box open must block plain digit navigation"
    );
    app.editor_import_open = false;
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("1".into()),
        iced::keyboard::Modifiers::empty(),
    )));
    assert_eq!(app.tab, crate::core::CockpitTab::Factory);

    // Alt or Shift modifiers must not trigger plain digit switching.
    for mods in [
        iced::keyboard::Modifiers::ALT,
        iced::keyboard::Modifiers::SHIFT,
    ] {
        drop(app.update(crate::shell::Message::KeyPressed(
            iced::keyboard::Key::Character("3".into()),
            mods,
        )));
        assert_eq!(
            app.tab,
            crate::core::CockpitTab::Factory,
            "mods {mods:?} must not trigger plain digit tab switch"
        );
    }

    // Palette open must block plain digit switching.
    app.hud.palette_open = true;
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("2".into()),
        iced::keyboard::Modifiers::empty(),
    )));
    assert_eq!(app.tab, crate::core::CockpitTab::Factory);
    app.hud.palette_open = false;

    // Focused interactive Rio terminal must block plain digit switching.
    app.tab = crate::core::CockpitTab::Panes;
    app.rio_session = Some(make_headless_rio("ready\r\n")?);
    app.rio_interactive = true;
    app.rio_focused = true;
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character("1".into()),
        iced::keyboard::Modifiers::empty(),
    )));
    assert_eq!(app.tab, crate::core::CockpitTab::Panes);
    Ok(())
}

fn assert_capture_and_stale_control_reset(
    app: &mut crate::shell::CockpitApp,
    ep: u64,
) -> Result<(), String> {
    app.pane_capture_inflight = true;
    app.capture_in_flight = Some(("aspen3".to_owned(), "t1".to_owned()));
    drop(app.update(crate::shell::Message::PaneCaptured(
        ep,
        true,
        Err("temporary timeout".to_owned()),
    )));
    assert!(!app.pane_capture_inflight);
    assert!(app.capture_in_flight.is_none());

    app.rio_session = Some(make_headless_rio("ok\r\n")?);
    app.pane_control_renew_inflight = true;
    drop(app.update(crate::shell::Message::PaneControlAutoRenewed(
        ep.saturating_sub(1),
        "aspen3".to_owned(),
        "t1".to_owned(),
        Err(crate::client::MutationError::Message("stale".to_owned())),
    )));
    assert!(app.pane_control_renew_inflight);
    drop(app.update(crate::shell::Message::PaneControlAutoRenewed(
        ep,
        "aspen3".to_owned(),
        "t1".to_owned(),
        Err(crate::client::MutationError::Message("err".to_owned())),
    )));
    assert!(!app.pane_control_renew_inflight);
    Ok(())
}

fn assert_cairn_stale_and_endpoint_switch_reset(app: &mut crate::shell::CockpitApp, ep: u64) {
    app.cairn_inspected = Some(("org/repo".to_owned(), "change-b".to_owned(), false));
    app.cairn_detail_loading = true;
    drop(app.update(crate::shell::Message::CairnDetailLoaded(
        ep,
        "org/repo".to_owned(),
        "change-a".to_owned(),
        Err("404".to_owned()),
    )));
    assert!(app.cairn_detail_loading);
    drop(app.update(crate::shell::Message::CairnDetailLoaded(
        ep,
        "org/repo".to_owned(),
        "change-b".to_owned(),
        Err("404".to_owned()),
    )));
    assert!(!app.cairn_detail_loading);

    app.cairn_sync_inflight = true;
    app.slurm_cairn_dag_inflight = true;
    app.cairn_detail_loading = true;
    app.cairn_archived_loading = true;
    app.pane_capture_inflight = true;
    app.capture_in_flight = Some(("aspen3".to_owned(), "t1".to_owned()));
    app.pane_control_renew_inflight = true;
    app.egglog_inflight = true;
    drop(app.update(crate::shell::Message::SwitchEndpoint(
        "https://kiln.blr.dev///".to_owned(),
    )));
    assert_eq!(app.url, "https://kiln.blr.dev");
    assert!(!app.cairn_sync_inflight);
    assert!(!app.slurm_cairn_dag_inflight);
    assert!(!app.cairn_detail_loading);
    assert!(!app.cairn_archived_loading);
    assert!(!app.pane_capture_inflight);
    assert!(app.capture_in_flight.is_none());
    assert!(!app.pane_control_renew_inflight);
    assert!(!app.egglog_inflight);
    assert!(app.rio_session.is_none());
}

#[test]
fn inflight_flags_reset_cleanly_on_capture_fallback_stale_events_and_endpoint_switch()
-> Result<(), String> {
    let mut app = make_cockpit(
        crate::core::DEFAULT_LOCAL_URL,
        crate::core::CockpitTab::Panes,
    );
    app.snapshot.head_rv = 1183;
    app.snapshot.hc_connections_rv = 0;
    assert_eq!(app.current_hc_expected_rv(), None);
    app.snapshot.hc_connections_rv = 4;
    assert_eq!(app.current_hc_expected_rv(), Some(4));

    let ep = app.endpoint_gen;
    assert_capture_and_stale_control_reset(&mut app, ep)?;
    assert_cairn_stale_and_endpoint_switch_reset(&mut app, ep);
    Ok(())
}

#[test]
fn egglog_local_remote_only_guidance_empty_guard_and_lazy_init() {
    let mut app = make_cockpit(
        crate::core::DEFAULT_LOCAL_URL,
        crate::core::CockpitTab::Egglog,
    );

    drop(app.update(crate::shell::Message::RunEgglogRemote));
    assert!(!app.egglog_inflight);
    assert!(
        app.egglog_output
            .as_deref()
            .is_some_and(|o| o.contains("REMOTE ONLY"))
    );
    assert!(
        app.egglog_output
            .as_deref()
            .is_some_and(|o| o.contains("OFFLINE CHECK"))
    );

    app.egglog_editor = Some(iced::widget::text_editor::Content::with_text("   \n  "));
    drop(app.update(crate::shell::Message::RunEgglogOffline));
    assert!(
        app.egglog_output
            .as_deref()
            .is_some_and(|o| o.contains("empty"))
    );

    drop(app.update(crate::shell::Message::LoadEgglogSample(
        crate::core::SAMPLE_EGGLOG_MERGE,
    )));
    drop(app.update(crate::shell::Message::RunEgglogOffline));
    assert!(
        app.egglog_output
            .as_deref()
            .is_some_and(|o| o.contains("verified") || o.contains("semantic_merge"))
    );

    app.egglog_editor = None;
    drop(app.update(crate::shell::Message::EgglogEdited(
        iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(' ')),
    )));
    assert!(app.egglog_editor.is_some());

    drop(app.update(crate::shell::Message::SwitchEndpoint(
        crate::core::DEFAULT_REMOTE_URL.to_owned(),
    )));
    let ep = app.endpoint_gen;
    drop(app.update(crate::shell::Message::RunEgglogRemote));
    assert!(app.egglog_inflight);
    drop(app.update(crate::shell::Message::EgglogFinished(
        ep,
        Err("HTTP 404: no such route".to_owned()),
    )));
    assert!(!app.egglog_inflight);
    assert!(
        app.egglog_output
            .as_deref()
            .is_some_and(|o| o.contains("OFFLINE CHECK"))
    );
    assert!(
        app.egglog_output
            .as_deref()
            .is_some_and(|o| o.contains("SWITCH -> REMOTE"))
    );
}
