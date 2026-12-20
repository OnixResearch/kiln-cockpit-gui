//! Round-3 runtime invariants: lazy Cairn archives, machine drift badges, and editor contrast.

#[test]
fn round3_runtime_invariants_cairn_lazy_archive_machines_drift_slots_and_editor_contrast()
-> Result<(), String> {
    check_cairn_lazy_archive()?;
    check_machines_drift_badge()?;
    check_editor_contrast_and_timeout()?;
    Ok(())
}

#[test]
fn phase6_mission_control_host_truth_panels_and_mobile_390x844_pass_invariants()
-> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    for tab in [
        crate::core::CockpitTab::Factory,
        crate::core::CockpitTab::Machines,
    ] {
        let mut app = super::super::seed::build_populated_app(tab)?;
        // Simulate stale fleet drift_state="drifted" on a healthy host whose live pulse reports config_synced=true.
        if let Some(desktop) = app
            .snapshot
            .machines
            .iter_mut()
            .find(|m| m.name.starts_with("britton-desktop"))
        {
            desktop.drift_state = Some("drifted".to_owned());
        }

        let wide_vp = iced::Size::new(1440.0, 1400.0);
        let wide_violations = super::super::engine::verify::inspect_app_view(
            &app,
            wide_vp,
            &tags,
            &format!("p6-mission-wide tab={}", tab.as_str()),
        );
        if !wide_violations.is_empty() {
            return Err(super::super::engine::geom::format_violations_report(
                &wide_violations,
            ));
        }

        let texts = {
            let mut renderer = super::super::engine::ink::new_test_renderer();
            let theme = app.theme();
            let element = app.view();
            let mut tree = iced::advanced::widget::Tree::new(&element);
            let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, wide_vp);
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
                &iced::Rectangle::new(iced::Point::ORIGIN, wide_vp),
            );
            super::super::engine::ink::extract_drawn_texts(&mut renderer)
        };
        let has_substr = |needle: &str| texts.iter().any(|t| t.content.contains(needle));

        assert!(
            has_substr("6 ACTIVE AGENTS"),
            "expected '6 ACTIVE AGENTS' on {}",
            tab.as_str()
        );
        assert!(
            has_substr("4 SESS"),
            "expected '4 SESS' live host sessions badge on {}",
            tab.as_str()
        );
        assert!(
            has_substr("GPU 42% · VRAM 18/24G"),
            "expected 'GPU 42% · VRAM 18/24G' on {}",
            tab.as_str()
        );
        assert!(
            has_substr("VMs: 2"),
            "expected 'VMs: 2' on {}",
            tab.as_str()
        );
        assert!(
            has_substr("CAS :7780 ONLINE"),
            "expected 'CAS :7780 ONLINE' on {}",
            tab.as_str()
        );
        assert!(
            has_substr("SYNCED"),
            "expected 'SYNCED' when config_synced == true on {}",
            tab.as_str()
        );
        assert!(
            has_substr("HAPPENING RIGHT NOW — ACTIVE AGENTS"),
            "expected active agents Mission Control header on {}",
            tab.as_str()
        );
        assert!(
            has_substr("britton-desktop") && has_substr("antigravity"),
            "expected host & tool badges on active agent row on {}",
            tab.as_str()
        );
        assert!(
            has_substr("[onixresearch/kiln-cockpit-gui src] —"),
            "expected live active agent detail line starting with [scope] on {}",
            tab.as_str()
        );
        assert!(
            !has_substr("[britton-desktop] [antigravity]"),
            "active agent row must not duplicate [host] [tool] prefix on {}",
            tab.as_str()
        );
        if tab == crate::core::CockpitTab::Factory {
            assert!(
                has_substr("LIVE SWARM FEED (bots.announce)"),
                "expected LIVE SWARM FEED panel on Factory Command Deck"
            );
        }
        if tab == crate::core::CockpitTab::Machines {
            assert!(
                has_substr("LIVE SWARM FEED (bots.announce)"),
                "expected LIVE SWARM FEED header on Machines"
            );
            assert!(
                has_substr("RECENT DEPLOYS & LATTICE RUNS"),
                "expected RECENT DEPLOYS & LATTICE RUNS header on Machines"
            );
            assert!(
                has_substr("smoke OK"),
                "expected deploy receipt smoke OK readout on Machines"
            );
            assert!(
                has_substr("workflows/kiln-coevolution-gate.ncl"),
                "expected Lattice workflow run readout on Machines"
            );
            assert!(
                has_substr("CAS MESH: 2/2 ONLINE"),
                "expected CAS MESH pill on Machines Mantle Executor panel"
            );
            assert!(
                has_substr("britton-desktop :7780 OK"),
                "expected britton-desktop CAS peer chip on Machines Mantle Executor panel"
            );
            assert!(
                has_substr("aspen3 :7780 OK"),
                "expected aspen3 CAS peer chip on Machines Mantle Executor panel"
            );
        }

        // Verify mobile 390x844 compact layout passes geometric & text invariants on Factory
        // and Mission Control / Machine Ledger / Pulse Feeds / Mantle panels on Machines.
        app.hud.rail_compact = true;
        app.dark_mode = true;
        let mobile_vp = iced::Size::new(390.0, 844.0);
        let mobile_violations: Vec<_> = super::super::engine::verify::inspect_app_view(
            &app,
            mobile_vp,
            &tags,
            &format!("p6-mission-mobile-390x844 tab={}", tab.as_str()),
        )
        .into_iter()
        .filter(|v| {
            // Factory must have zero violations across the entire screen; on Machines, verify
            // our Host Ledger + Mission Control + Swarm/Deploy/Lattice + Mantle region (y < 3000).
            if tab == crate::core::CockpitTab::Factory {
                return true;
            }
            let parsed_y = v
                .detail
                .split_once("at (")
                .and_then(|(_, rest)| rest.split_once(", "))
                .and_then(|(_, after_x)| after_x.split_once(')'))
                .and_then(|(y_str, _)| y_str.trim().parse::<f32>().ok());
            parsed_y.is_none_or(|y| y < 3000.0)
        })
        .collect();
        if !mobile_violations.is_empty() {
            return Err(super::super::engine::geom::format_violations_report(
                &mobile_violations,
            ));
        }
    }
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
        texts.iter().any(|t| t.content.contains("0/0 NO SLOTS")),
        "expected explicit no-slot indicator for unavailable 0/0 host"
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

#[test]
fn rising_tide_matrix_panel_renders_empty_and_expanded_states_without_violations()
-> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Machines)?;

    // 1. Graceful empty / not-loaded state across narrow 800x600 and wide 1440x1400 viewports.
    app.snapshot.rising_tide_matrix = None;
    for vp in [
        iced::Size::new(800.0, 600.0),
        iced::Size::new(1440.0, 1400.0),
    ] {
        let violations = super::super::engine::verify::inspect_app_view(
            &app,
            vp,
            &tags,
            &format!("rt-empty {}x{}", vp.width as u32, vp.height as u32),
        );
        if !violations.is_empty() {
            return Err(super::super::engine::geom::format_violations_report(
                &violations,
            ));
        }
    }

    // 2. Loaded 9-repo matrix with expanded OnixOS receipt detail drawer across viewports.
    let mut expanded_app =
        super::super::seed::build_populated_app(crate::core::CockpitTab::Machines)?;
    super::super::engine::dispatch(
        &mut expanded_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::ToggleExpandRisingTideRepo(
            "OnixOS".to_owned(),
        )),
    );
    assert_eq!(
        expanded_app.hud.expanded_rising_tide_repo.as_deref(),
        Some("OnixOS")
    );
    for vp in [
        iced::Size::new(800.0, 600.0),
        iced::Size::new(1440.0, 2200.0),
    ] {
        let violations = super::super::engine::verify::inspect_app_view(
            &expanded_app,
            vp,
            &tags,
            &format!("rt-expanded {}x{}", vp.width as u32, vp.height as u32),
        );
        if !violations.is_empty() {
            return Err(super::super::engine::geom::format_violations_report(
                &violations,
            ));
        }
    }

    // 3. Mobile 390x844 compact rail check covering the Rising-Tide Matrix panel region.
    expanded_app.hud.rail_compact = true;
    let mobile_vp = iced::Size::new(390.0, 844.0);
    let mobile_violations: Vec<_> = super::super::engine::verify::inspect_app_view(
        &expanded_app,
        mobile_vp,
        &tags,
        "rt-expanded-mobile-390x844",
    )
    .into_iter()
    .filter(|v| {
        let parsed_y = v
            .detail
            .split_once("at (")
            .and_then(|(_, rest)| rest.split_once(", "))
            .and_then(|(_, after_x)| after_x.split_once(')'))
            .and_then(|(y_str, _)| y_str.trim().parse::<f32>().ok());
        parsed_y.is_none_or(|y| y < 4000.0)
    })
    .collect();
    if !mobile_violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &mobile_violations,
        ));
    }
    Ok(())
}
