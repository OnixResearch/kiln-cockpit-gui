//! Keyboard HUD: `Ctrl/⌘K` palette, `g`-chords, `?` help, `Esc` unwinding, rail collapse.

#[test]
fn ctrl_k_palette_filters_and_executes_highlighted_view() -> Result<(), String> {
    let mut app = super::populated(crate::core::CockpitTab::Machines)?;
    super::press(&mut app, "k", iced::keyboard::Modifiers::CTRL);
    assert!(app.hud.palette_open);
    super::send(&mut app, crate::shell::UiMsg::PaletteQueryChanged("go to inbox".to_owned()));
    let first = app.palette_matches().into_iter().next();
    assert_eq!(first.map(|e| e.id), Some("view:inbox".to_owned()));
    super::press_named(&mut app, iced::keyboard::key::Named::ArrowDown);
    super::press_named(&mut app, iced::keyboard::key::Named::ArrowUp);
    assert_eq!(app.hud.palette_selected, 0);
    super::press_named(&mut app, iced::keyboard::key::Named::Enter);
    assert!(!app.hud.palette_open);
    assert_eq!(app.tab, crate::core::CockpitTab::Inbox);
    assert_eq!(
        crate::core::upgrade::format_route(&app.current_route()),
        "#/inbox"
    );

    super::press(&mut app, "k", iced::keyboard::Modifiers::CTRL);
    super::send(
        &mut app,
        crate::shell::UiMsg::PaletteQueryChanged("pause fleet dispatch".to_owned()),
    );
    super::send(&mut app, crate::shell::UiMsg::PaletteSubmit);
    assert!(app.pending.is_none(), "token callers cannot toggle dispatch");
    assert!(app.hud.palette_open, "refused rows keep the palette open");
    assert!(
        app.notice
            .as_deref()
            .is_some_and(|n| n.starts_with("Pause fleet dispatch — ")),
        "refusal reason is surfaced inline"
    );
    let title = super::admitted_mutation_title(&app)?;
    super::send(&mut app, crate::shell::UiMsg::PaletteQueryChanged(title));
    super::send(&mut app, crate::shell::UiMsg::PaletteSubmit);
    assert!(app.pending.is_some(), "palette mutation stages a confirmation");
    super::press(&mut app, "k", iced::keyboard::Modifiers::CTRL);
    super::press_named(&mut app, iced::keyboard::key::Named::Escape);
    assert!(!app.hud.palette_open, "Esc closes the palette first");
    assert!(app.pending.is_some(), "staged mutation survives palette Esc");
    super::press_named(&mut app, iced::keyboard::key::Named::Escape);
    assert!(app.pending.is_none());
    Ok(())
}

#[test]
fn g_chords_jump_views_and_help_toggles() -> Result<(), String> {
    let mut app = super::populated(crate::core::CockpitTab::Machines)?;
    let none = iced::keyboard::Modifiers::empty();
    super::press(&mut app, "g", none);
    assert!(app.hud.chord_armed(crate::client::unix_now_ms()));
    super::press(&mut app, "i", none);
    assert_eq!(app.tab, crate::core::CockpitTab::Inbox);
    assert!(app.hud.chord.since_ms.is_none());
    super::press(&mut app, "g", none);
    super::press(&mut app, "m", none);
    assert_eq!(app.tab, crate::core::CockpitTab::Machines);
    super::press(&mut app, "m", none);
    assert_eq!(app.tab, crate::core::CockpitTab::Machines, "bare m is inert");

    super::press(&mut app, "?", iced::keyboard::Modifiers::SHIFT);
    assert!(app.hud.help_open);
    app.filter = "aspen".to_owned();
    super::press_named(&mut app, iced::keyboard::key::Named::Escape);
    assert!(!app.hud.help_open);
    assert_eq!(app.filter, "aspen", "Esc closes help before clearing the filter");

    app.hud.expanded_host = Some("aspen3".to_owned());
    super::press_named(&mut app, iced::keyboard::key::Named::Escape);
    assert!(app.hud.expanded_host.is_none());
    super::press_named(&mut app, iced::keyboard::key::Named::Escape);
    assert!(app.filter.is_empty());

    super::send(&mut app, crate::shell::UiMsg::ToggleRail);
    assert!(app.hud.rail_compact);
    super::send(&mut app, crate::shell::UiMsg::ToggleRail);
    assert!(!app.hud.rail_compact);
    Ok(())
}

#[test]
fn enter_confirms_staged_mutation_and_expands_host_route() -> Result<(), String> {
    let mut app = super::populated(crate::core::CockpitTab::Machines)?;
    let host = app
        .snapshot
        .machines
        .first()
        .map(|m| m.name.clone())
        .ok_or("seeded machine")?;
    super::send(&mut app, crate::shell::UiMsg::ToggleExpandHost(host.clone()));
    assert_eq!(
        crate::core::upgrade::format_route(&app.current_route()),
        format!("#/machines/{host}")
    );
    super::press(&mut app, "k", iced::keyboard::Modifiers::CTRL);
    let title = super::admitted_mutation_title(&app)?;
    super::send(&mut app, crate::shell::UiMsg::PaletteQueryChanged(title));
    super::press_named(&mut app, iced::keyboard::key::Named::Enter);
    assert!(app.pending.is_some());
    super::press_named(&mut app, iced::keyboard::key::Named::Enter);
    assert!(app.pending.is_none(), "Enter confirms the staged mutation");
    assert!(
        app.hud.pending_audit_meta.is_some(),
        "confirmation is tracked as in flight"
    );
    Ok(())
}
