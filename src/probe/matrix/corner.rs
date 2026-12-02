//! Empty, disconnected, read-only, paused merge-train, and Esc priority chain invariants.

const EDGE_VIEWPORTS: [iced::Size; 2] = [
    iced::Size::new(900.0, 700.0),
    iced::Size::new(1280.0, 800.0),
];

#[test]
fn empty_readonly_paused_and_wave_receipt_edge_states_pass_invariants() -> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(64);
    check_empty_paused_views(&tags, &mut violations);
    let mut app = build_readonly_wave_app()?;
    for &tab in &super::ALL_TABS {
        super::super::engine::dispatch(&mut app, crate::shell::Message::SelectTab(tab));
        for &vp in &EDGE_VIEWPORTS {
            let ctx = format!(
                "readonly-edge tab={} {}x{}",
                tab.as_str(),
                vp.width as u32,
                vp.height as u32
            );
            super::push_violations(
                &mut violations,
                super::super::engine::verify::inspect_app_view(&app, vp, &tags, &ctx),
            );
        }
    }
    check_escape_and_min_module(&mut app)?;
    if !violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &violations,
        ));
    }
    Ok(())
}

fn check_empty_paused_views(
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) {
    for &tab in &super::ALL_TABS {
        let mut modules = crate::core::CockpitModuleConfig::default();
        modules.enable(crate::core::CockpitTab::Egglog);
        let (mut app, _) =
            crate::shell::CockpitApp::new("https://kiln.blr.dev".to_owned(), modules, tab);
        app.loading = false;
        app.snapshot.dispatch_state = "paused".to_owned();
        app.snapshot.error = Some(
            "coordinator unreachable at https://kiln.blr.dev: connection timed out after 5000ms"
                .to_owned(),
        );
        for &vp in &EDGE_VIEWPORTS {
            let ctx = format!(
                "empty-paused tab={} {}x{}",
                tab.as_str(),
                vp.width as u32,
                vp.height as u32
            );
            super::push_violations(
                violations,
                super::super::engine::verify::inspect_app_view(&app, vp, tags, &ctx),
            );
        }
    }
}

fn build_readonly_wave_app() -> Result<crate::shell::CockpitApp, String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Machines)?;
    app.snapshot.whoami = Some(kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "readonly-auditor@onix.dev".to_owned(),
        machine: "audit-laptop".to_owned(),
        user_login: Some("readonly-auditor@onix.dev".to_owned()),
        token_id: Some("tok_readonly_001".to_owned()),
        role: kiln_fleet_core::tokens::TokenRole::ReadOnly,
        allowed_repos: vec!["onixresearch/kiln".to_owned()],
        can_mutate_work: false,
        can_write_cairn: false,
        can_manage_projects: false,
        can_control_panes: false,
        is_admin: false,
    });
    if let Some(mt) = app.snapshot.merge_train.as_mut() {
        mt.paused = true;
        mt.paused_by = Some("britton@onix.dev".to_owned());
        mt.paused_reason =
            Some("holding merge train while investigating flaky integration runner".to_owned());
        if let Some(first_entry) = mt.queue.first().cloned()
            && let Some(second_entry) = mt.queue.get(1).cloned()
            && let Some(bisect) = mt.bisect.as_mut()
        {
            bisect.phase = crate::core::MergeTrainBisectPhaseView::PairProbeSecond {
                first: first_entry,
                first_landed_sha: "abcdef1234567890".to_owned(),
                first_completed_at_ms: app.snapshot.observed_at_ms.saturating_sub(30_000),
                first_conflict_iterations: 1,
                second: second_entry,
            };
        }
    }
    app.slurm_cairn_dag_open = true;
    app.slurm_cairn_dag_form.last_wave = Some(build_wave_receipt_fixture()?);
    Ok(app)
}

fn build_wave_receipt_fixture()
-> Result<kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse, String> {
    serde_json::from_value(serde_json::json!({
        "wave_id": "wave-0196f8-dryrun-01",
        "repository": "onixresearch/kiln",
        "agent_kind": "omp",
        "partition": "gpu-h100",
        "dry_run": true,
        "submitted_count": 2,
        "skipped_count": 1,
        "nodes": [
            {
                "change_id": "add-kiln-deterministic-fuzzer-pipeline-00",
                "stage": "ready",
                "slurm_job_id": "slurm:55001",
                "dependency_expr": null,
                "depends_on": [],
                "skipped_reason": null
            },
            {
                "change_id": "add-kiln-cockpit-gui-deterministic-fuzzer-pipeline-01",
                "stage": "tasks",
                "slurm_job_id": null,
                "dependency_expr": "afterok:55001",
                "depends_on": ["add-kiln-deterministic-fuzzer-pipeline-00"],
                "skipped_reason": null
            },
            {
                "change_id": "archived-legacy-cairn-migration-02",
                "stage": "proposal",
                "slurm_job_id": null,
                "dependency_expr": null,
                "depends_on": [],
                "skipped_reason": "proposal incomplete"
            }
        ]
    }))
    .map_err(|e| format!("wave receipt fixture json: {e}"))
}

fn check_escape_and_min_module(app: &mut crate::shell::CockpitApp) -> Result<(), String> {
    super::super::engine::dispatch(
        app,
        crate::shell::Message::SelectTab(crate::core::CockpitTab::Machines),
    );
    let peer_auth = super::peer_admin_auth();
    app.pending = Some(crate::core::PendingMutation::DispatchPause {
        witness: crate::core::prove_dispatch_toggle(&peer_auth, "running", true)
            .map_err(|b| b.reason())?,
    });
    app.modules_drawer_open = true;
    app.filter = "aspen3".to_owned();
    let esc = crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
    );
    super::super::engine::dispatch(app, esc.clone());
    if app.pending.is_some() || !app.modules_drawer_open || app.filter.is_empty() {
        return Err("Esc #1 should close pending mutation only".to_owned());
    }
    super::super::engine::dispatch(app, esc.clone());
    if app.modules_drawer_open || app.filter.is_empty() {
        return Err("Esc #2 should close modules drawer only".to_owned());
    }
    super::super::engine::dispatch(app, esc);
    if !app.filter.is_empty() {
        return Err("Esc #3 should clear filter".to_owned());
    }
    for &tab in &super::ALL_TABS {
        super::super::engine::dispatch(app, crate::shell::Message::ToggleModule(tab));
    }
    if app.modules.enabled_tabs().len() != 1 {
        return Err(format!(
            "expected exactly 1 remaining enabled module, got {}",
            app.modules.enabled_tabs().len()
        ));
    }
    if !app.modules.is_enabled(app.tab) {
        return Err("active tab fell out of enabled modules".to_owned());
    }
    Ok(())
}
