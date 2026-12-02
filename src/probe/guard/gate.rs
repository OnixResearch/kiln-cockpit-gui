//! Unlaunchable Cairn DAG Slurm launch refusal regression test.

#[test]
fn completed_or_unlaunchable_cairn_changes_cannot_trigger_live_slurm_launch() -> Result<(), String>
{
    let mut app = build_unlaunchable_cairn_app()?;
    assert_eq!(
        crate::core::evaluate_cairn_dag_launchability(
            &app.snapshot.cairn_changes,
            "onixcomputer/onix-core",
            None,
        ),
        crate::core::CairnDagLaunchability::AllTasksCompleted { active_nodes: 1 }
    );
    assert!(
        crate::core::slurm_cairn_dag_candidate_changes(
            &app.snapshot.cairn_changes,
            "onixcomputer/onix-core",
        )
        .is_empty()
    );
    verify_unlaunchable_layout(&mut app)?;
    verify_unlaunchable_refusals(&mut app)?;
    verify_open_and_disabled_slurm_behavior(&mut app)
}

fn build_unlaunchable_cairn_app() -> Result<crate::shell::CockpitApp, String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Cairn)?;
    app.slurm_cairn_dag_open = true;
    app.snapshot.projects.push(crate::core::ProjectRecordView {
        repository: "onixcomputer/onix-core".to_owned(),
        project: "onix-core-ext".to_owned(),
        checkout: Some("/home/brittonr/git/onixcomputer/onix-core".to_owned()),
        mode: "dispatchable".to_owned(),
        source: "dynamic".to_owned(),
        enabled: true,
        cairn_detected: true,
        added_at_ms: 1_796_228_000_000,
    });
    app.snapshot.cairn_changes = vec![
        cairn_change(
            "onixcomputer/onix-core",
            "done-only",
            ("ready", false),
            (60, 60),
            (Vec::new(), "Already finished all tasks"),
        ),
        cairn_change(
            "onixcomputer/onix-core",
            "archived-change",
            ("archived", true),
            (0, 4),
            (Vec::new(), "Archived"),
        ),
        cairn_change(
            "onixresearch/cyclic",
            "cyc-a",
            ("ready", false),
            (0, 2),
            (vec!["cyc-b".to_owned()], "Cycle A"),
        ),
        cairn_change(
            "onixresearch/cyclic",
            "cyc-b",
            ("ready", false),
            (0, 2),
            (vec!["cyc-a".to_owned()], "Cycle B"),
        ),
    ];
    app.slurm_cairn_dag_form.repository = "onixcomputer/onix-core".to_owned();
    app.slurm_cairn_dag_form.root_change_id = None;
    Ok(app)
}

fn cairn_change(
    repository: &str,
    change_id: &str,
    stage_flag: (&str, bool),
    tasks: (u32, u32),
    meta: (Vec<String>, &str),
) -> crate::core::CairnChangeSummaryView {
    let (stage, is_archived) = stage_flag;
    let (task_done, task_total) = tasks;
    let (depends_on, summary) = meta;
    crate::core::CairnChangeSummaryView {
        repository: repository.to_owned(),
        change_id: change_id.to_owned(),
        stage: stage.to_owned(),
        archived: is_archived,
        has_proposal: true,
        has_design: true,
        has_tasks: true,
        task_done,
        task_total,
        depends_on,
        summary: summary.to_owned(),
        updated_ms: 1_796_228_000_000,
    }
}

fn verify_unlaunchable_layout(app: &mut crate::shell::CockpitApp) -> Result<(), String> {
    let tags = super::super::engine::model::WidgetTags::detect();
    let mut violations = Vec::with_capacity(32);
    for is_dark in [false, true] {
        app.dark_mode = is_dark;
        for vp in [
            iced::Size::new(800.0, 600.0),
            iced::Size::new(1532.0, 966.0),
        ] {
            super::super::matrix::push_violations(
                &mut violations,
                super::super::engine::verify::inspect_app_view(
                    app,
                    vp,
                    &tags,
                    &format!("cairn-all-done dark={is_dark} {}x{}", vp.width, vp.height),
                ),
            );
        }
    }
    if !violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &violations,
        ));
    }
    Ok(())
}

fn verify_unlaunchable_refusals(app: &mut crate::shell::CockpitApp) -> Result<(), String> {
    for (repo, root) in [
        ("onixcomputer/onix-core", Some("done-only")),
        ("onixcomputer/onix-core", None),
        ("onixcomputer/onix-core", Some("archived-change")),
        ("onixresearch/cyclic", Some("cyc-a")),
        ("onixresearch/cyclic", None),
    ] {
        app.pending = None;
        app.notice = None;
        if let Some(cid) = root {
            super::super::engine::dispatch(
                app,
                crate::shell::Message::RunSlurmCairnDagForChange {
                    repository: repo.to_owned(),
                    change_id: cid.to_owned(),
                    dry_run: false,
                },
            );
        } else {
            app.slurm_cairn_dag_form.repository = repo.to_owned();
            app.slurm_cairn_dag_form.root_change_id = None;
            super::super::engine::dispatch(
                app,
                crate::shell::Message::RunSlurmCairnDag { dry_run: false },
            );
        }
        if app.pending.is_some() {
            return Err(format!(
                "unlaunchable Cairn selection ({repo}, {root:?}) unexpectedly armed pending"
            ));
        }
        if app.notice.is_none() {
            return Err(format!(
                "unlaunchable Cairn selection ({repo}, {root:?}) did not set refusal notice"
            ));
        }
    }
    Ok(())
}

fn verify_open_and_disabled_slurm_behavior(
    app: &mut crate::shell::CockpitApp,
) -> Result<(), String> {
    app.snapshot.cairn_changes.push(cairn_change(
        "onixcomputer/onix-core",
        "still-open",
        ("ready", false),
        (1, 4),
        (Vec::new(), "Remaining work"),
    ));
    app.pending = None;
    super::super::engine::dispatch(
        app,
        crate::shell::Message::RunSlurmCairnDagForChange {
            repository: "onixcomputer/onix-core".to_owned(),
            change_id: "still-open".to_owned(),
            dry_run: false,
        },
    );
    if app.pending.is_none() {
        return Err("incomplete active Cairn change should arm pending".to_owned());
    }
    if let Some(slurm) = app.snapshot.slurm_status.as_mut() {
        slurm.enabled = false;
    }
    app.pending = None;
    super::super::engine::dispatch(
        app,
        crate::shell::Message::RunSlurmCairnDagForChange {
            repository: "onixcomputer/onix-core".to_owned(),
            change_id: "still-open".to_owned(),
            dry_run: false,
        },
    );
    if app.pending.is_some() {
        return Err("disabled Slurm must never arm live launch pending".to_owned());
    }
    Ok(())
}
