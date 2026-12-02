//! Illegal-mutation proofs for Cairn & Projects (K1-K7).

pub(super) fn verify_cairn_illegal_mutations() -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Cairn)?;
    super::super::seed::attach_cairn_inspector(&mut app);
    let peer_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        None,
        vec!["*"],
        "britton-desktop",
    );
    let peer_auth = crate::core::CallerAuthContext::from_whoami(Some(&peer_whoami), true);
    verify_sync_validate_and_depend(&mut app, &peer_whoami, &peer_auth);
    verify_cairn_promote_gates(&mut app, &peer_auth);
    verify_cairn_dag_no_checkout(&mut app);
    verify_cairn_create_and_archive(&mut app, &peer_auth);
    Ok(())
}

fn verify_sync_validate_and_depend(
    app: &mut crate::shell::CockpitApp,
    peer_whoami: &kiln_fleet_core::wire_types::CallerWhoamiDto,
    peer_auth: &crate::core::CallerAuthContext<'_>,
) {
    app.snapshot.whoami = Some(super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::RepoWriter,
        Some("tok_rw"),
        vec!["*"],
        "dev-box",
    ));
    app.cairn_sync_inflight = false;
    super::super::engine::dispatch(app, crate::shell::Message::SyncAllCairns);
    assert!(
        !app.cairn_sync_inflight,
        "K1: RepoWriter must never start SyncAllCairns"
    );
    app.snapshot.whoami = Some(peer_whoami.clone());
    assert!(
        app.prove_cairn_validate_target(
            "onixresearch/kiln",
            "archived-kiln-legacy-wave-000",
            Some(true),
        )
        .is_err(),
        "K2: archived change must fail CairnValidate"
    );
    app.snapshot.whoami = Some(super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::ReadOnly,
        Some("tok_ro"),
        vec!["*"],
        "audit-box",
    ));
    assert!(
        app.prove_cairn_validate_target(
            "onixresearch/kiln",
            "add-kiln-deterministic-fuzzer-pipeline-000",
            Some(false),
        )
        .is_err(),
        "K2: ReadOnly must fail CairnValidate"
    );
    app.snapshot.whoami = Some(peer_whoami.clone());
    verify_cairn_depend_refusals(peer_auth);
}

fn verify_cairn_depend_refusals(peer_auth: &crate::core::CallerAuthContext<'_>) {
    let mut graph = std::collections::BTreeMap::new();
    graph.insert("chg-a".to_owned(), vec!["chg-b".to_owned()]);
    graph.insert("chg-b".to_owned(), Vec::new());
    for (case_name, is_archived, cid, dep) in [
        ("archived", true, "chg-a", "chg-b"),
        ("self-dep", false, "chg-a", "chg-a"),
        ("missing-target", false, "chg-a", "does-not-exist"),
        ("cycle", false, "chg-b", "chg-a"),
    ] {
        assert!(
            crate::core::prove_cairn_depend(
                peer_auth,
                &crate::core::CairnDependInput {
                    repository: "onixresearch/kiln",
                    change_id: cid,
                    dependency: dep,
                    add: true,
                    project_has_checkout: true,
                    archived: is_archived,
                    active_graph: &graph,
                },
            )
            .is_err(),
            "K3: CairnDepend ({case_name}) must fail"
        );
    }
}

fn verify_cairn_promote_gates(
    app: &mut crate::shell::CockpitApp,
    peer_auth: &crate::core::CallerAuthContext<'_>,
) {
    let pr_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::PrAuthor,
        Some("tok_pr"),
        vec!["*"],
        "pr-box",
    );
    let pr_auth = crate::core::CallerAuthContext::from_whoami(Some(&pr_whoami), true);
    assert!(
        crate::core::prove_cairn_promote(&pr_auth, &super::promote_input(true, true, 1, 4))
            .is_err(),
        "K4: PrAuthor must not prove CairnPromote"
    );
    for (case_name, is_dispatchable, is_validation_passed, done, total) in [
        ("observed-project", false, true, 1, 4),
        ("gates-failed", true, false, 1, 4),
        ("all-tasks-done", true, true, 4, 4),
    ] {
        assert!(
            crate::core::prove_cairn_promote(
                peer_auth,
                &super::promote_input(is_dispatchable, is_validation_passed, done, total),
            )
            .is_err(),
            "K4: CairnPromote ({case_name}) must fail"
        );
    }
    for (stage, has_design, has_tasks, total) in [
        ("proposal", false, false, 0),
        ("design", true, false, 0),
        ("tasks", true, true, 0),
    ] {
        let summary = crate::core::CairnChangeSummaryView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: format!("k4-stage-{stage}"),
            stage: stage.to_owned(),
            archived: false,
            has_proposal: true,
            has_design,
            has_tasks,
            task_done: 0,
            task_total: total,
            depends_on: Vec::new(),
            summary: "Incomplete stage".to_owned(),
            updated_ms: 1,
        };
        assert!(
            !crate::core::cairn_structural_gates_pass(&summary, &[]),
            "K4: stage={stage} (total={total}) must fail cairn_structural_gates_pass"
        );
    }
    verify_zero_task_inspector_promote(app);
}

fn verify_zero_task_inspector_promote(app: &mut crate::shell::CockpitApp) {
    app.cairn_inspected = Some((
        "onixresearch/kiln".to_owned(),
        "k4-zero-tasks".to_owned(),
        false,
    ));
    app.cairn_validation = None;
    app.cairn_detail = Some(crate::core::CairnChangeDetailView {
        repository: "onixresearch/kiln".to_owned(),
        change_id: "k4-zero-tasks".to_owned(),
        stage: "tasks".to_owned(),
        archived: false,
        proposal: "# Proposal".to_owned(),
        design: "# Design".to_owned(),
        tasks: "# Tasks".to_owned(),
        specs: Vec::new(),
        depends_on: Vec::new(),
        task_items: Vec::new(),
        proposal_blake3: None,
        design_blake3: None,
        tasks_blake3: None,
    });
    app.pending = None;
    super::super::engine::dispatch(app, crate::shell::Message::SubmitCairnPromote);
    assert!(
        app.pending.is_none(),
        "K4: inspector SubmitCairnPromote on tasks(0/0) must never arm pending"
    );
}

fn verify_cairn_dag_no_checkout(app: &mut crate::shell::CockpitApp) {
    app.snapshot.projects.push(crate::core::ProjectRecordView {
        repository: "onixresearch/no-checkout-repo".to_owned(),
        project: "no-checkout".to_owned(),
        checkout: None,
        mode: "dispatchable".to_owned(),
        source: "dynamic".to_owned(),
        enabled: true,
        cairn_detected: true,
        added_at_ms: 1,
    });
    app.snapshot
        .cairn_changes
        .push(crate::core::CairnChangeSummaryView {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            change_id: "nc-1".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 0,
            task_total: 2,
            depends_on: Vec::new(),
            summary: "No checkout".to_owned(),
            updated_ms: 1,
        });
    app.pending = None;
    app.slurm_cairn_dag_inflight = false;
    super::super::engine::dispatch(
        app,
        crate::shell::Message::RunSlurmCairnDagForChange {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            change_id: "nc-1".to_owned(),
            dry_run: true,
        },
    );
    assert!(
        !app.slurm_cairn_dag_inflight,
        "K5: dry-run preview without checkout must never fire"
    );
    super::super::engine::dispatch(
        app,
        crate::shell::Message::RunSlurmCairnDagForChange {
            repository: "onixresearch/no-checkout-repo".to_owned(),
            change_id: "nc-1".to_owned(),
            dry_run: false,
        },
    );
    assert!(
        app.pending.is_none(),
        "K5: live launch without checkout must never arm pending"
    );
}

fn verify_cairn_create_and_archive(
    app: &mut crate::shell::CockpitApp,
    peer_auth: &crate::core::CallerAuthContext<'_>,
) {
    app.cairn_create_form = crate::core::CairnCreateForm {
        repository: "onixresearch/no-checkout-repo".to_owned(),
        change_id: "nc-1".to_owned(),
        request: "Duplicate ID and no checkout".to_owned(),
        domain: String::new(),
    };
    super::super::engine::dispatch(app, crate::shell::Message::SubmitCairnCreate);
    assert!(
        app.pending.is_none(),
        "K6: duplicate / no-checkout CairnCreate must never arm pending"
    );
    if let Some(detail) = app.cairn_detail.as_mut() {
        detail.archived = true;
    }
    super::super::engine::dispatch(app, crate::shell::Message::SaveCairnArtifact);
    assert!(
        app.pending.is_none(),
        "K7: SaveCairnArtifact on archived change must never arm pending"
    );
    assert!(
        crate::core::prove_cairn_archive(peer_auth, "onixresearch/kiln", "chg-a", true, true)
            .is_err(),
        "K7: archiving already-archived change must fail"
    );
    app.snapshot.whoami = Some(super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::RepoWriter,
        Some("tok_rw"),
        vec!["*"],
        "dev-box",
    ));
    app.project_enroll_form = crate::core::ProjectEnrollForm {
        repository: "onixresearch/new-repo".to_owned(),
        project: "new-repo".to_owned(),
        checkout: "/home/brittonr/git/onixresearch/new-repo".to_owned(),
        dispatchable: true,
    };
    super::super::engine::dispatch(app, crate::shell::Message::SubmitProjectEnroll);
    assert!(
        app.pending.is_none(),
        "K7: RepoWriter must never arm EnrollProject"
    );
}
