//! Pass-5 adversarial strings, Unicode/ANSI, simultaneous banners, and offline recovery.

const ADVERSARIAL_VIEWPORTS: [iced::Size; 4] = [
    iced::Size::new(800.0, 600.0),
    iced::Size::new(1100.0, 750.0),
    iced::Size::new(1440.0, 900.0),
    iced::Size::new(1920.0, 1080.0),
];

#[test]
fn pass5_adversarial_strings_unicode_ansi_offline_and_simultaneous_banners() -> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(64);
    let (snap, long_reason) = build_adversarial_snapshot()?;
    check_adversarial_tabs(&snap, &long_reason, &tags, &mut violations)?;
    check_offline_and_recovery(&tags, &mut violations)?;
    if !violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &violations,
        ));
    }
    Ok(())
}

fn build_adversarial_snapshot() -> Result<(crate::core::CockpitSnapshot, String), String> {
    let long_repo = format!("onixresearch/{}", "ultra-long-repo-segment-".repeat(8));
    let long_change = format!("add-{}", "unbroken-cairn-change-identifier-".repeat(6));
    let long_title = format!(
        "Übersicht café résumé 日本語テスト \x1b[31mANSI-RED\x1b[0m {}",
        "W".repeat(180)
    );
    let long_reason = format!(
        "Schlüsselprüfung 制御テスト \x1b[1;33mWARN\x1b[0m {}",
        "reason_token_".repeat(16)
    );
    let mut snap = super::super::seed::dense_cockpit_snapshot()?;
    snap.error = Some(format!(
        "Coordinator degraded: \x1b[31mHTTP 503\x1b[0m upstream timeout on {}",
        "node-".repeat(30)
    ));
    if let Some(m) = snap.machines.first_mut() {
        m.pause_reason = Some(long_reason.clone());
        m.drift_detail = Some(format!("rev café/日本語 {}", "a".repeat(120)));
    }
    if let Some(c) = snap.claims.first_mut() {
        c.scope = format!("{long_repo} crates/{}", "path_".repeat(25));
        c.purpose = long_title.clone();
    }
    if let Some(w) = snap.work.first_mut() {
        w.repository = long_repo.clone();
        w.title = long_title.clone();
    }
    if let Some(chg) = snap.cairn_changes.first_mut() {
        chg.repository = long_repo;
        chg.change_id = long_change;
        chg.summary = long_title;
    }
    Ok((snap, long_reason))
}

fn check_adversarial_tabs(
    snap: &crate::core::CockpitSnapshot,
    long_reason: &str,
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<(), String> {
    let peer_auth = super::super::matrix::peer_admin_auth();
    for &tab in &super::super::matrix::ALL_TABS {
        let mut modules = crate::core::CockpitModuleConfig::default();
        modules.enable(crate::core::CockpitTab::Egglog);
        let (mut app, _) =
            crate::shell::CockpitApp::new("http://127.0.0.1:8095".to_owned(), modules, tab);
        let ep_gen = app.endpoint_gen;
        super::super::engine::dispatch(
            &mut app,
            crate::shell::Message::SnapshotLoaded(ep_gen, Box::new(snap.clone())),
        );
        app.loading = false;
        app.conflict_banner = Some(crate::core::ConflictBanner {
            kind: crate::core::ConflictKind::CairnCas,
            title: "CAIRN CAS CONFLICT (409)".to_owned(),
            detail: long_reason.to_owned(),
            current_rv: Some(99_999),
            current_blake3: Some("a".repeat(64)),
            holder: Some("alice@onix.dev".to_owned()),
        });
        app.pending = Some(crate::core::PendingMutation::PauseMachine {
            witness: crate::core::prove_machine_pause(
                &peer_auth,
                "aspen3-gpu-cluster-node-us-east-01",
                &[],
                &std::collections::BTreeSet::new(),
            )
            .map_err(|b| b.reason())?,
            reason: long_reason.to_owned(),
        });
        app.notice = Some(format!("Notice café 日本語: {}", "x".repeat(160)));
        for &vp in &ADVERSARIAL_VIEWPORTS {
            let ctx = format!(
                "p5-adversarial tab={} {}x{}",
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
    Ok(())
}

fn check_offline_and_recovery(
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<(), String> {
    let mut modules = crate::core::CockpitModuleConfig::default();
    modules.enable(crate::core::CockpitTab::Egglog);
    let (mut app, _) = crate::shell::CockpitApp::new(
        "http://127.0.0.1:8095".to_owned(),
        modules,
        crate::core::CockpitTab::Machines,
    );
    let ep_gen = app.endpoint_gen;
    let offline_snap = crate::core::CockpitSnapshot {
        dispatch_state: "unreachable".to_owned(),
        error: Some("GET http://127.0.0.1:8095/v1/snapshot: connection refused".to_owned()),
        observed_at_ms: 0,
        head_rv: 0,
        ..crate::core::CockpitSnapshot::default()
    };
    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::SnapshotLoaded(ep_gen, Box::new(offline_snap)),
    );
    if app.snapshot.dispatch_state != "unreachable" || app.snapshot.error.is_none() {
        return Err("offline snapshot did not transition into unreachable error state".to_owned());
    }
    for &tab in &super::super::matrix::ALL_TABS {
        super::super::engine::dispatch(&mut app, crate::shell::Message::SelectTab(tab));
        super::super::matrix::push_violations(
            violations,
            super::super::engine::verify::inspect_app_view(
                &app,
                iced::Size::new(900.0, 700.0),
                tags,
                &format!("p5-offline tab={}", tab.as_str()),
            ),
        );
    }
    let recovered = super::super::seed::dense_cockpit_snapshot()?;
    super::super::engine::dispatch(
        &mut app,
        crate::shell::Message::SnapshotLoaded(ep_gen, Box::new(recovered)),
    );
    if app.snapshot.error.is_some() || app.snapshot.observed_at_ms == 0 {
        return Err("recovery snapshot failed to clear offline error state".to_owned());
    }
    for &tab in &super::super::matrix::ALL_TABS {
        super::super::engine::dispatch(&mut app, crate::shell::Message::SelectTab(tab));
        super::super::matrix::push_violations(
            violations,
            super::super::engine::verify::inspect_app_view(
                &app,
                iced::Size::new(1100.0, 750.0),
                tags,
                &format!("p5-recovered tab={}", tab.as_str()),
            ),
        );
    }
    Ok(())
}
