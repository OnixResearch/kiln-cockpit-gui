//! Round-3 runtime invariants: lazy Cairn archives, machine drift badges, and editor contrast.

#[test]
fn round3_runtime_invariants_cairn_lazy_archive_machines_drift_slots_and_editor_contrast()
-> Result<(), String> {
    check_cairn_lazy_archive()?;
    check_machines_drift_badge()?;
    check_editor_contrast_and_timeout()?;
    Ok(())
}

fn check_cairn_lazy_archive() -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Cairn)?;
    app.snapshot.cairn_changes.retain(|c| !c.archived);
    assert!(!app.cairn_archived_loaded);
    assert!(!app.cairn_archived_loading);

    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Archived),
    );
    assert!(app.cairn_archived_loading);

    let archived_item = crate::core::CairnChangeSummaryView {
        repository: "onixresearch/kiln".to_owned(),
        change_id: "archived-change-01".to_owned(),
        stage: "archived".to_owned(),
        archived: true,
        ..crate::core::CairnChangeSummaryView::default()
    };
    let ep_gen = app.endpoint_gen;
    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::CairnArchivedLoaded(ep_gen, Ok(vec![archived_item])),
    );
    assert!(app.cairn_archived_loaded);
    assert!(!app.cairn_archived_loading);
    assert!(
        app.snapshot
            .cairn_changes
            .iter()
            .any(|c| c.change_id == "archived-change-01" && c.archived)
    );

    let mut active_only_snap = app.snapshot.clone();
    active_only_snap.cairn_changes.retain(|c| !c.archived);
    let ep_gen_2 = app.endpoint_gen;
    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::SnapshotLoaded(ep_gen_2, Box::new(active_only_snap)),
    );
    assert!(
        app.snapshot
            .cairn_changes
            .iter()
            .any(|c| c.change_id == "archived-change-01" && c.archived)
    );

    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::SwitchEndpoint("https://kiln.blr.dev".to_owned()),
    );
    assert!(!app.cairn_archived_loaded);
    assert!(app.cairn_archived_changes.is_empty());
    Ok(())
}

fn check_machines_drift_badge() -> Result<(), String> {
    let mut mach_app = super::super::seed::build_populated_app(crate::core::CockpitTab::Machines)?;
    mach_app.snapshot.machines = vec![crate::core::MachineRow {
        name: "aspen1".to_owned(),
        health: "unavailable".to_owned(),
        draining: false,
        free_slots: 0,
        cap_slots: 0,
        drift_state: Some("unknown".to_owned()),
        drift_detail: Some("missing machine spec".to_owned()),
        ..crate::core::MachineRow::default()
    }];
    let vp = iced::Size::new(1100.0, 760.0);
    let mut renderer = super::super::engine::ink::new_test_renderer();
    let theme = mach_app.theme();
    let element = mach_app.view();
    let mut tree = iced::advanced::widget::Tree::new(&element);
    let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, vp);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = iced::advanced::layout::Layout::new(&node);
    let style = iced::advanced::renderer::Style {
        text_color: iced::Color::BLACK,
    };
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &style,
        layout,
        iced::mouse::Cursor::Unavailable,
        &iced::Rectangle::new(iced::Point::ORIGIN, vp),
    );
    let texts = super::super::engine::ink::extract_drawn_texts(&mut renderer);
    assert!(
        texts.iter().any(|t| t.content.trim() == "DRIFT: UNKNOWN"),
        "expected DRIFT: UNKNOWN badge"
    );
    assert!(
        !texts.iter().any(|t| t.content.trim() == "UNKNOWN"),
        "bare UNKNOWN badge must not appear"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.content.contains("SLOTS 0/0 (UNCONFIGURED)")),
        "expected unconfigured slot indicator for unavailable 0/0 host"
    );
    Ok(())
}

fn check_editor_contrast_and_timeout() -> Result<(), String> {
    for is_dark in [false, true] {
        let p = crate::theme::KilnPalette::for_mode(is_dark);
        let accents = [
            p.warning,
            p.info,
            p.success,
            p.primary,
            crate::theme::BRAND_RED,
        ];
        for bg in accents {
            let fg = crate::views::editor::contrasting_ink(bg);
            let ratio = super::super::engine::geom::contrast_ratio(fg, bg);
            if ratio < 4.5 {
                return Err(format!(
                    "editor badge contrast too low ({ratio:.2}:1) in dark={is_dark} for bg={bg:?} fg={fg:?}"
                ));
            }
        }
    }
    let mut ed_app = super::super::seed::build_populated_app(crate::core::CockpitTab::Editor)?;
    super::super::engine::dispatch(
        &mut ed_app,
        crate::shell::Message::EditorSelectedTimeoutChanged(String::new()),
    );
    if let Some(nid) = ed_app.graph_editor.selected_node() {
        assert_eq!(ed_app.graph_editor.meta(nid).map(|m| m.timeout_ms), Some(0));
    }
    Ok(())
}
