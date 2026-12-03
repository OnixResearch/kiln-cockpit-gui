//! Pass-1 narrow 800x600 and tall lower-half forms/drawers invariant verification.

const CHECK_VIEWPORTS: [iced::Size; 3] = [
    iced::Size::new(800.0, 600.0),
    iced::Size::new(800.0, 2200.0),
    iced::Size::new(1100.0, 2300.0),
];

#[test]
fn pass1_narrow_800x600_and_lower_half_forms_drawers_pass_invariants() -> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(64);
    for &tab in &super::super::matrix::ALL_TABS {
        for &is_dark in &[false, true] {
            let theme_name = if is_dark { "dark" } else { "paper" };
            let mut app = super::super::seed::build_populated_app(tab)?;
            app.dark_mode = is_dark;
            app.modules_drawer_open = true;
            configure_tab_forms(&mut app, tab)?;
            for &vp in &CHECK_VIEWPORTS {
                let ctx = format!(
                    "p1-offline tab={} {}x{} theme={theme_name}",
                    tab.as_str(),
                    vp.width as u32,
                    vp.height as u32
                );
                super::super::matrix::push_violations(
                    &mut violations,
                    super::super::engine::verify::inspect_app_view(&app, vp, &tags, &ctx),
                );
            }
        }
    }
    check_cairn_archived_and_editor_exports(&tags, &mut violations)?;
    if !violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &violations,
        ));
    }
    Ok(())
}

fn configure_tab_forms(
    app: &mut crate::shell::CockpitApp,
    tab: crate::core::CockpitTab,
) -> Result<(), String> {
    match tab {
        crate::core::CockpitTab::Factory
        | crate::core::CockpitTab::Machines
        | crate::core::CockpitTab::Inbox => {}
        crate::core::CockpitTab::Claims => {
            app.claim_renew_session_input = "01a22d92-ae72-70c8-ad91-28a001425d56".to_owned();
        }
        crate::core::CockpitTab::Work => {
            app.work_show_admit_form = true;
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
            app.projects_show_all = true;
            app.project_show_enroll_form = true;
            app.cairn_show_create_form = true;
            app.slurm_cairn_dag_open = true;
            super::super::seed::attach_cairn_inspector(app);
        }
        crate::core::CockpitTab::Editor => {
            super::super::engine::dispatch(
                app,
                crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Cairn),
            );
            super::super::engine::dispatch(
                app,
                crate::shell::Message::EditorLoadCairnProject("onixresearch/kiln".to_owned()),
            );
            super::super::engine::dispatch(
                app,
                crate::shell::Message::EditorSetExportFormat(
                    crate::blueprint::ExportFormat::Markdown,
                ),
            );
            app.editor_import_open = true;
        }
        crate::core::CockpitTab::Egglog => {
            app.egglog_output = Some(
                "FAILED: counterexample found — merge conflict between branch-a and branch-b"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

fn check_cairn_archived_and_editor_exports(
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) -> Result<(), String> {
    for &is_dark in &[false, true] {
        let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Cairn)?;
        app.dark_mode = is_dark;
        super::super::engine::dispatch(
            &mut app,
            crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Archived),
        );
        for &vp in &[
            iced::Size::new(800.0, 600.0),
            iced::Size::new(1100.0, 1600.0),
        ] {
            let ctx = format!(
                "p1-offline cairn_archived {}x{} dark={is_dark}",
                vp.width as u32, vp.height as u32
            );
            super::super::matrix::push_violations(
                violations,
                super::super::engine::verify::inspect_app_view(&app, vp, tags, &ctx),
            );
        }
    }
    for &is_dark in &[false, true] {
        let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Editor)?;
        app.dark_mode = is_dark;
        super::super::engine::dispatch(
            &mut app,
            crate::shell::Message::EditorSetExportFormat(crate::blueprint::ExportFormat::Nickel),
        );
        super::super::matrix::push_violations(
            violations,
            super::super::engine::verify::inspect_app_view(
                &app,
                iced::Size::new(800.0, 1400.0),
                tags,
                &format!("p1-offline editor_lattice_ncl 800x1400 dark={is_dark}"),
            ),
        );
        super::super::engine::dispatch(
            &mut app,
            crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Cairn),
        );
        super::super::engine::dispatch(
            &mut app,
            crate::shell::Message::EditorSetExportFormat(crate::blueprint::ExportFormat::Json),
        );
        super::super::matrix::push_violations(
            violations,
            super::super::engine::verify::inspect_app_view(
                &app,
                iced::Size::new(800.0, 1400.0),
                tags,
                &format!("p1-offline editor_cairn_json 800x1400 dark={is_dark}"),
            ),
        );
    }
    Ok(())
}
