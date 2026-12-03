//! Illegal-mutation proofs for Machines (M1-M7) and Claims & Tokens (C1-C4).

pub(super) fn verify_machines_illegal_mutations() -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Machines)?;
    let peer_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        None,
        vec!["*"],
        "britton-desktop-primary-workstation",
    );
    app.snapshot.whoami = Some(peer_whoami.clone());
    let peer_auth = crate::core::CallerAuthContext::from_whoami(Some(&peer_whoami), true);
    let rw_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::RepoWriter,
        Some("tok_rw"),
        vec!["*"],
        "dev-box",
    );
    let rw_auth = crate::core::CallerAuthContext::from_whoami(Some(&rw_whoami), true);

    verify_machine_policy_and_providers(&app, &peer_auth, &rw_auth);
    verify_slurm_submit_refusals(&mut app);
    verify_remediation_and_finalizer_refusals(&peer_auth);
    Ok(())
}

fn verify_machine_policy_and_providers(
    app: &crate::shell::CockpitApp,
    peer_auth: &crate::core::CallerAuthContext<'_>,
    rw_auth: &crate::core::CallerAuthContext<'_>,
) {
    assert!(
        crate::core::prove_machine_resume(peer_auth, "aspen4-aarch64-builder-node", true).is_err(),
        "M1: degraded paused host must not prove resume"
    );
    assert!(
        crate::core::prove_live_policy_reload(
            rw_auth,
            crate::core::LivePolicyReloadMode::ReloadDisk,
        )
        .is_err(),
        "M2: RepoWriter must not reload live policy"
    );
    assert!(
        crate::core::prove_live_policy_reload(
            rw_auth,
            crate::core::LivePolicyReloadMode::Reconcile,
        )
        .is_err(),
        "M2: RepoWriter must not toggle autonomous_reconcile"
    );
    for bad_provider in [
        kiln_fleet_core::autoscaler::ComputeProviderKind::CloudApi,
        kiln_fleet_core::autoscaler::ComputeProviderKind::BareMetalWake,
        kiln_fleet_core::autoscaler::ComputeProviderKind::DryRun,
    ] {
        assert!(
            crate::core::prove_compute_scale_apply(peer_auth, "nix-builders", bad_provider, true)
                .is_err(),
            "M3: provider {bad_provider:?} must fail closed"
        );
    }
    assert!(
        crate::core::prove_compute_scale_apply(
            peer_auth,
            "slurm-pool",
            kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm,
            false,
        )
        .is_err(),
        "M3: disabled Slurm provider must fail closed"
    );
    let readiness = crate::core::slurm_readiness_from_status(app.snapshot.slurm_status.as_ref());
    for terminal_state in ["COMPLETED", "FAILED", "CANCELLED", "TIMEOUT"] {
        assert!(
            crate::core::prove_slurm_cancel(
                peer_auth,
                readiness.as_ref(),
                "slurm:48291",
                terminal_state,
            )
            .is_err(),
            "M4: terminal Slurm job ({terminal_state}) must not prove cancel"
        );
    }
    assert!(
        crate::core::prove_slurm_cancel(rw_auth, readiness.as_ref(), "slurm:48291", "RUNNING")
            .is_err(),
        "M4: RepoWriter must not prove Slurm cancel"
    );
}

fn verify_slurm_submit_refusals(app: &mut crate::shell::CockpitApp) {
    app.slurm_submit_form = crate::core::SlurmSubmitForm {
        partition: "gpu-h100".to_owned(),
        cpus: "4".to_owned(),
        gpus: "0".to_owned(),
        mem_mb: "4096".to_owned(),
        time_min: "30".to_owned(),
        command: "   ".to_owned(),
    };
    app.pending = None;
    super::super::engine::dispatch(app, crate::shell::Message::SubmitSlurmJobForm);
    assert!(
        app.pending.is_none(),
        "M5: empty command must never arm Slurm submit"
    );

    app.slurm_submit_form.command = "echo hi".to_owned();
    app.slurm_submit_form.partition = "nonexistent-partition".to_owned();
    super::super::engine::dispatch(app, crate::shell::Message::SubmitSlurmJobForm);
    assert!(
        app.pending.is_none(),
        "M5: unknown partition must never arm Slurm submit"
    );

    app.slurm_submit_form.partition = "gpu-h100".to_owned();
    if let Some(slurm) = app.snapshot.slurm_status.as_mut() {
        slurm.active_jobs = slurm.max_in_flight;
    }
    super::super::engine::dispatch(app, crate::shell::Message::SubmitSlurmJobForm);
    assert!(
        app.pending.is_none(),
        "M5: full Slurm capacity must never arm Slurm submit"
    );

    app.snapshot.slurm_status = None;
    super::super::engine::dispatch(app, crate::shell::Message::SubmitSlurmJobForm);
    assert!(
        app.pending.is_none(),
        "M5: slurm_status == None must fail closed"
    );
}

fn verify_remediation_and_finalizer_refusals(peer_auth: &crate::core::CallerAuthContext<'_>) {
    let pr_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::PrAuthor,
        Some("tok_pr"),
        vec!["*"],
        "pr-box",
    );
    let pr_auth = crate::core::CallerAuthContext::from_whoami(Some(&pr_whoami), true);
    assert!(
        crate::core::prove_remediation_apply(&pr_auth, "onixresearch/kiln:cand-1:cargo-test")
            .is_err(),
        "M6: PrAuthor must not prove remediation apply"
    );
    assert!(
        crate::core::prove_finalizer_force_clear(
            peer_auth,
            &kiln_fleet_core::action_witnesses::FinalizerForceClearInput {
                attempt_id: "att-running",
                phase: "running",
                pending: &["worktree_pruned"],
                key: "worktree_pruned",
                reason: "verified clean",
            },
        )
        .is_err(),
        "M7: running-phase finalizer must not prove force-clear"
    );
    assert!(
        crate::core::prove_finalizer_force_clear(
            peer_auth,
            &kiln_fleet_core::action_witnesses::FinalizerForceClearInput {
                attempt_id: "att-stuck",
                phase: "finalizer_stuck",
                pending: &["worktree_pruned"],
                key: "worktree_pruned",
                reason: "   ",
            },
        )
        .is_err(),
        "M7: blank reason must not prove force-clear"
    );
    let tok_admin = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        Some("tok_adm"),
        vec!["*"],
        "laptop",
    );
    let tok_admin_auth = crate::core::CallerAuthContext::from_whoami(Some(&tok_admin), true);
    assert!(
        crate::core::prove_finalizer_force_clear(
            &tok_admin_auth,
            &kiln_fleet_core::action_witnesses::FinalizerForceClearInput {
                attempt_id: "att-stuck",
                phase: "finalizer_stuck",
                pending: &["worktree_pruned"],
                key: "worktree_pruned",
                reason: "verified clean",
            },
        )
        .is_err(),
        "M7: API-token Admin must not prove peer-only force-clear"
    );
}

pub(super) fn verify_claims_illegal_mutations() -> Result<(), String> {
    let mut app = super::super::seed::build_populated_app(crate::core::CockpitTab::Claims)?;
    let now_ms = app.snapshot.observed_at_ms;
    let peer_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::Admin,
        None,
        vec!["*"],
        "britton-desktop",
    );
    let peer_auth = crate::core::CallerAuthContext::from_whoami(Some(&peer_whoami), true);
    assert!(
        crate::core::prove_claim_renew(
            &peer_auth,
            &kiln_fleet_core::action_witnesses::ClaimRenewInput {
                identity: "claim-001",
                fence: 1900,
                is_open: true,
                expires_ms: Some(now_ms.saturating_sub(1_000)),
                now_ms,
                holder_host: Some("britton-desktop"),
            },
        )
        .is_err(),
        "C1: expired claim must not prove renew"
    );
    let rw_whoami = super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::RepoWriter,
        Some("tok_rw"),
        vec!["*"],
        "other-host",
    );
    let rw_auth = crate::core::CallerAuthContext::from_whoami(Some(&rw_whoami), true);
    assert!(
        crate::core::prove_claim_renew(
            &rw_auth,
            &kiln_fleet_core::action_witnesses::ClaimRenewInput {
                identity: "claim-001",
                fence: 1900,
                is_open: true,
                expires_ms: Some(now_ms.saturating_add(60_000)),
                now_ms,
                holder_host: Some("aspen3"),
            },
        )
        .is_err(),
        "C2: non-operator on foreign host must not prove claim renew"
    );
    assert!(
        crate::core::prove_claim_release(&rw_auth, "claim-001", 1900, true, Some("aspen3"))
            .is_err(),
        "C2: non-operator on foreign host must not prove claim release"
    );
    verify_claim_session_and_token_refusals(&mut app, &peer_whoami, &peer_auth, &rw_auth);
    Ok(())
}

fn verify_claim_session_and_token_refusals(
    app: &mut crate::shell::CockpitApp,
    peer_whoami: &kiln_fleet_core::wire_types::CallerWhoamiDto,
    peer_auth: &crate::core::CallerAuthContext<'_>,
    rw_auth: &crate::core::CallerAuthContext<'_>,
) {
    app.snapshot.whoami = Some(super::make_whoami(
        kiln_fleet_core::tokens::TokenRole::ReadOnly,
        Some("tok_ro"),
        vec!["*"],
        "audit-box",
    ));
    app.pending = None;
    super::super::engine::dispatch(
        app,
        crate::shell::Message::RequestRenewSession(Some("agy-session-00".to_owned())),
    );
    assert!(
        app.pending.is_none(),
        "C3: ReadOnly must never arm RenewSession"
    );
    app.snapshot.whoami = Some(peer_whoami.clone());
    app.snapshot.claims.clear();
    app.snapshot.claim_meta.clear();
    app.claim_renew_session_input.clear();
    super::super::engine::dispatch(app, crate::shell::Message::RequestRenewSession(None));
    assert!(
        app.pending.is_none(),
        "C3: empty session must never arm RenewSession"
    );
    assert!(
        crate::core::prove_token_revoke(rw_auth, "tok_01", false).is_err(),
        "C4: RepoWriter must not prove token revoke"
    );
    assert!(
        crate::core::prove_token_revoke(peer_auth, "tok_revoked", true).is_err(),
        "C4: already-revoked token must not prove revoke"
    );
}
