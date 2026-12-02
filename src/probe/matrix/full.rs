//! Exhaustive cross-tab, cross-viewport, cross-theme layout invariant sweep.

#[test]
fn exhaustive_sweep_all_views_and_viewports_passes_invariants() -> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut all_violations = Vec::with_capacity(64);
    for &tab in &super::ALL_TABS {
        for &(w, h) in &super::super::engine::VIEWPORTS {
            let vp = iced::Size::new(w, h);
            for &is_dark in &[false, true] {
                let mut app = super::super::seed::build_populated_app(tab)?;
                app.dark_mode = is_dark;
                let theme_tag = if is_dark { "dark" } else { "light" };
                let ctx = format!(
                    "dense tab={} {}x{} theme={theme_tag}",
                    tab.as_str(),
                    w as u32,
                    h as u32
                );
                super::push_violations(
                    &mut all_violations,
                    super::super::engine::verify::inspect_app_view(&app, vp, &tags, &ctx),
                );
                open_tab_drawers_and_banners(&mut app, tab)?;
                let ctx_open = format!(
                    "dense-open tab={} {}x{} theme={theme_tag}",
                    tab.as_str(),
                    w as u32,
                    h as u32
                );
                super::push_violations(
                    &mut all_violations,
                    super::super::engine::verify::inspect_app_view(&app, vp, &tags, &ctx_open),
                );
            }
        }
    }
    if !all_violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &all_violations,
        ));
    }
    Ok(())
}

fn open_tab_drawers_and_banners(
    app: &mut crate::shell::CockpitApp,
    tab: crate::core::CockpitTab,
) -> Result<(), String> {
    app.modules_drawer_open = true;
    let peer_auth = super::peer_admin_auth();
    app.pending = Some(crate::core::PendingMutation::PauseMachine {
        witness: crate::core::prove_machine_pause(
            &peer_auth,
            "aspen3-gpu-cluster-node-us-east-01",
            &[],
            &std::collections::BTreeSet::new(),
        )
        .map_err(|b| b.reason())?,
        reason: "scheduled kernel update".to_owned(),
    });
    app.conflict_banner = Some(crate::core::ConflictBanner {
        kind: crate::core::ConflictKind::FleetCas,
        title: "CONFLICT 409 · STALE RV".to_owned(),
        detail: "Resource version 48921 superseded by 48924; reload latest state.".to_owned(),
        current_rv: Some(48_924),
        current_blake3: None,
        holder: None,
    });
    app.notice =
        Some("Dispatched dry-run verification across 15 enrolled repositories.".to_owned());
    app.filter = "kiln".to_owned();
    match tab {
        crate::core::CockpitTab::Work => {
            app.work_show_admit_form = true;
            app.work_mine_only = true;
            if let Some(first_work) = app.snapshot.work.first() {
                app.work_inspected_key = Some(crate::core::work_meta_key(
                    &first_work.repository,
                    &first_work.title,
                ));
            }
        }
        crate::core::CockpitTab::MergeQueue => {
            app.mq_show_enqueue_form = true;
            app.mq_selected_pr = Some(706);
            app.mq_eject_confirm_open = true;
        }
        crate::core::CockpitTab::Panes => {
            app.hc_show_register_form = true;
            super::super::seed::attach_headless_rio(app)?;
        }
        crate::core::CockpitTab::Cairn => {
            app.project_show_enroll_form = true;
            app.cairn_show_create_form = true;
            app.slurm_cairn_dag_open = true;
            super::super::seed::attach_cairn_inspector(app);
        }
        crate::core::CockpitTab::Editor => {
            app.editor_import_open = true;
            super::super::engine::dispatch(
                app,
                crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Cairn),
            );
        }
        _ => {}
    }
    Ok(())
}
