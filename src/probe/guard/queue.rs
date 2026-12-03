//! Illegal-mutation proofs for Work Queue (W1-W4) and Merge Queue (Q1-Q4).

pub(super) fn verify_work_illegal_mutations() -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Work)?;
    let ro_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::ReadOnly,
        Some("tok_ro"),
        vec!["*"],
        "box",
    );
    let ro_auth = crate::core::CallerAuthContext::from_whoami(Some(&ro_whoami), true);
    let pr_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::PrAuthor,
        Some("tok_pr"),
        vec!["*"],
        "box",
    );
    let pr_auth = crate::core::CallerAuthContext::from_whoami(Some(&pr_whoami), true);
    let peer_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        None,
        vec!["*"],
        "britton-desktop",
    );
    let peer_auth = crate::core::CallerAuthContext::from_whoami(Some(&peer_whoami), true);
    verify_pr_approval_and_budget_refusals(&ro_auth, &pr_auth, &peer_auth);
    verify_work_admit_and_slurm_refusals(&mut app, &peer_whoami, &peer_auth);
    Ok(())
}

fn verify_pr_approval_and_budget_refusals(
    ro_auth: &crate::core::CallerAuthContext<'_>,
    pr_auth: &crate::core::CallerAuthContext<'_>,
    peer_auth: &crate::core::CallerAuthContext<'_>,
) {
    assert!(
        crate::core::prove_pr_approval_decision(
            ro_auth,
            &kiln_fleet_core::action_witnesses::PrApprovalDecisionInput {
                approval_id: "apr_1",
                repository: Some("onixresearch/kiln"),
                candidate_id: "cand_1",
                is_pending: true,
                approve: true,
                reason: None,
            },
        )
        .is_err(),
        "W1: ReadOnly must not prove PR approval"
    );
    assert!(
        crate::core::prove_pr_approval_decision(
            pr_auth,
            &kiln_fleet_core::action_witnesses::PrApprovalDecisionInput {
                approval_id: "apr_1",
                repository: Some("onixresearch/kiln"),
                candidate_id: "cand_1",
                is_pending: true,
                approve: true,
                reason: None,
            },
        )
        .is_err(),
        "W1: PrAuthor must not prove PR approval"
    );
    assert!(
        crate::core::prove_pr_approval_decision(
            peer_auth,
            &kiln_fleet_core::action_witnesses::PrApprovalDecisionInput {
                approval_id: "apr_2",
                repository: Some("onixresearch/kiln"),
                candidate_id: "cand_2",
                is_pending: false,
                approve: true,
                reason: None,
            },
        )
        .is_err(),
        "W1: already-approved PR gate must not prove decision"
    );
    let valid_wid = "0123456789abcdef".repeat(4);
    assert!(
        crate::core::prove_work_budget_reset(peer_auth, &valid_wid, "onixresearch/kiln", 10, 10)
            .is_err(),
        "W2: budget at 10 cap must not prove +2 retry"
    );
    assert!(
        crate::core::prove_work_reprioritize(peer_auth, &valid_wid, "onixresearch/kiln", 80, 80)
            .is_err(),
        "W4: unchanged priority must not prove reprioritize"
    );
}

fn verify_work_admit_and_slurm_refusals(
    app: &mut crate::shell::CockpitApp,
    peer_whoami: &kiln_fleet_core::wire_types::CallerWhoamiDto,
    _peer_auth: &crate::core::CallerAuthContext<'_>,
) {
    app.snapshot
        .cairn_changes
        .push(crate::core::CairnChangeSummaryView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "w3-done-change".to_owned(),
            stage: "ready".to_owned(),
            archived: false,
            has_proposal: true,
            has_design: true,
            has_tasks: true,
            task_done: 5,
            task_total: 5,
            depends_on: Vec::new(),
            summary: "Completed".to_owned(),
            updated_ms: 1_796_228_000_000,
        });
    app.pending = None;
    super::super::engine::dispatch(
        app,
        crate::shell::Message::RunSlurmCairnDagForChange {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "w3-done-change".to_owned(),
            dry_run: false,
        },
    );
    assert!(
        app.pending.is_none(),
        "W3: completed Cairn change must never arm live Slurm launch"
    );

    app.snapshot.whoami = Some(super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::RepoWriter,
        Some("tok_rw_narrow"),
        vec!["onixresearch/only-this"],
        "dev-box",
    ));
    app.work_admit_form = crate::core::WorkAdmitForm {
        repository: "onixresearch/kiln".to_owned(),
        title: "out-of-scope-task".to_owned(),
        requested_outcome: "Should fail scope check".to_owned(),
        permitted_paths: String::new(),
        priority: "80".to_owned(),
        interactive: true,
        budget_attempts: "3".to_owned(),
    };
    app.pending = None;
    super::super::engine::dispatch(app, crate::shell::Message::SubmitWorkAdmit);
    assert!(
        app.pending.is_none(),
        "W4: narrow allowed_repos must block AdmitWork for out-of-scope repo"
    );
    app.snapshot.whoami = Some(peer_whoami.clone());
    app.work_admit_form.repository = "onixresearch/not-enrolled".to_owned();
    super::super::engine::dispatch(app, crate::shell::Message::SubmitWorkAdmit);
    assert!(
        app.pending.is_none(),
        "W4: unenrolled repo must block AdmitWork"
    );
}

pub(super) fn verify_merge_illegal_mutations() -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::MergeQueue)?;
    let peer_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        None,
        vec!["*"],
        "britton-desktop",
    );
    let peer_auth = crate::core::CallerAuthContext::from_whoami(Some(&peer_whoami), true);
    assert!(
        crate::core::prove_merge_train_flush(
            &peer_auth,
            &kiln_fleet_core::action_witnesses::MergeTrainFlushInput {
                paused: false,
                has_active_batch: true,
                has_bisect: false,
                queued_len: 5,
                has_target_base_sha: true,
            },
        )
        .is_err(),
        "Q1: FLUSH BATCH must fail while active batch is in flight"
    );
    assert!(
        crate::core::prove_merge_train_flush(
            &peer_auth,
            &kiln_fleet_core::action_witnesses::MergeTrainFlushInput {
                paused: true,
                has_active_batch: false,
                has_bisect: false,
                queued_len: 5,
                has_target_base_sha: true,
            },
        )
        .is_err(),
        "Q1: FLUSH BATCH must fail while train is paused"
    );
    assert!(
        crate::core::prove_merge_train_flush(
            &peer_auth,
            &kiln_fleet_core::action_witnesses::MergeTrainFlushInput {
                paused: false,
                has_active_batch: false,
                has_bisect: false,
                queued_len: 0,
                has_target_base_sha: true,
            },
        )
        .is_err(),
        "Q1: FLUSH BATCH must fail when queue is empty"
    );
    verify_merge_role_refusals(&mut app);
    app.snapshot.whoami = Some(peer_whoami);
    verify_merge_enqueue_and_reorder_refusals(&mut app);
    Ok(())
}

fn verify_merge_role_refusals(app: &mut crate::shell::CockpitApp) {
    let cases = [
        (
            "repo-writer",
            Some(super::make_whoami(
                kiln_fleet_core::tokens::TokenRole::RepoWriter,
                Some("tok_rw"),
                vec!["*"],
                "dev",
            )),
        ),
        ("whoami-none", None),
    ];
    for (lbl, whoami_opt) in cases {
        app.snapshot.whoami = whoami_opt;
        let auth = app.caller_auth_context();
        assert!(
            crate::core::prove_merge_train_pause(&auth, "tester", false).is_err(),
            "Q2: {lbl} must not prove MergeTrainPause"
        );
        assert!(
            crate::core::prove_merge_train_resume(&auth, "tester", true).is_err(),
            "Q2: {lbl} must not prove MergeTrainResume"
        );
        assert!(
            crate::core::prove_merge_train_flush(
                &auth,
                &kiln_fleet_core::action_witnesses::MergeTrainFlushInput {
                    paused: false,
                    has_active_batch: false,
                    has_bisect: false,
                    queued_len: 2,
                    has_target_base_sha: true,
                },
            )
            .is_err(),
            "Q2: {lbl} must not prove MergeTrainFlush"
        );
        assert!(
            crate::core::prove_merge_train_reorder(
                &auth,
                &kiln_fleet_core::action_witnesses::MergeTrainReorderInput {
                    actor: "tester",
                    pr_number: 705,
                    current_position: Some(2),
                    new_position: 1,
                    queue_len: 5,
                },
            )
            .is_err(),
            "Q2: {lbl} must not prove MergeTrainReorder"
        );
        assert!(
            crate::core::prove_merge_train_dequeue(&auth, "tester", 705).is_err(),
            "Q2: {lbl} must not prove MergeTrainDequeue"
        );
        app.mq_enqueue_form = enqueue_form("999", "onixresearch/kiln", "dev", true, "src/lib.rs");
        app.pending = None;
        super::super::engine::dispatch(app, crate::shell::Message::SubmitMergeQueueEnqueue);
        assert!(
            app.pending.is_none(),
            "Q2: {lbl} must never arm MergeTrainEnqueue"
        );
    }
}

fn verify_merge_enqueue_and_reorder_refusals(app: &mut crate::shell::CockpitApp) {
    let bad_forms = [
        (
            "unreviewed",
            enqueue_form("991", "onixresearch/kiln", "dev", false, ""),
        ),
        (
            "duplicate-pr",
            enqueue_form("705", "onixresearch/kiln", "dev", true, ""),
        ),
        (
            "wrong-branch",
            enqueue_form("992", "onixresearch/kiln", "main", true, ""),
        ),
        (
            "wrong-repo",
            enqueue_form("993", "onixresearch/other-repo", "dev", true, ""),
        ),
        ("empty-form", crate::core::MergeTrainEnqueueForm::default()),
    ];
    for (case_name, form) in bad_forms {
        app.mq_enqueue_form = form;
        app.pending = None;
        super::super::engine::dispatch(app, crate::shell::Message::SubmitMergeQueueEnqueue);
        assert!(
            app.pending.is_none(),
            "Q3: {case_name} must never arm MergeTrainEnqueue"
        );
    }
    app.mq_reorder_pos_input = "1".to_owned();
    app.pending = None;
    super::super::engine::dispatch(app, crate::shell::Message::SubmitMergeQueueReorder(705));
    assert!(
        app.pending.is_none(),
        "Q4: reorder to same position must never arm pending"
    );
    if let Some(mt) = app.snapshot.merge_train.as_mut() {
        mt.queue.clear();
    }
    super::super::engine::dispatch(app, crate::shell::Message::SubmitMergeQueueReorder(705));
    assert!(
        app.pending.is_none(),
        "Q4: reorder on empty queue must never arm pending"
    );
}

fn enqueue_form(
    pr: &str,
    repo: &str,
    branch: &str,
    is_reviewed: bool,
    paths: &str,
) -> crate::core::MergeTrainEnqueueForm {
    crate::core::MergeTrainEnqueueForm {
        pr_number: pr.to_owned(),
        repository: repo.to_owned(),
        target_branch: branch.to_owned(),
        head_sha: "deadbeef1234".to_owned(),
        change_id: String::new(),
        author: "tester".to_owned(),
        reviewed: is_reviewed,
        touched_paths: paths.to_owned(),
    }
}
