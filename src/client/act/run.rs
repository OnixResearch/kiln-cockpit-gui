//! Exhaustive mutation dispatch plus session, Slurm, and hc connection handlers.

enum MutationLane<'a> {
    HostClaim,
    AttemptGate,
    PolicyScale,
    MergeTrain,
    Work,
    PaneProject,
    Cairn,
    SessionCluster,
    Decision(&'a crate::core::upgrade::VerifiedDecisionAnswer),
}

fn classify_lane(mutation: &crate::core::PendingMutation) -> MutationLane<'_> {
    match mutation {
        crate::core::PendingMutation::DrainMachine { .. }
        | crate::core::PendingMutation::PauseMachine { .. }
        | crate::core::PendingMutation::ResumeMachine { .. }
        | crate::core::PendingMutation::DispatchPause { .. }
        | crate::core::PendingMutation::RenewClaim { .. }
        | crate::core::PendingMutation::ReleaseClaim { .. }
        | crate::core::PendingMutation::ForceClearFinalizer { .. } => MutationLane::HostClaim,
        crate::core::PendingMutation::PromptAttempt { .. }
        | crate::core::PendingMutation::InterruptAttempt { .. }
        | crate::core::PendingMutation::RevokeToken { .. }
        | crate::core::PendingMutation::DecidePrApproval { .. } => MutationLane::AttemptGate,
        crate::core::PendingMutation::ReloadConfig { .. }
        | crate::core::PendingMutation::ApplyRemediation { .. }
        | crate::core::PendingMutation::ApplyComputeScale { .. } => MutationLane::PolicyScale,
        crate::core::PendingMutation::MergeTrainPause { .. }
        | crate::core::PendingMutation::MergeTrainResume { .. }
        | crate::core::PendingMutation::MergeTrainDequeue { .. }
        | crate::core::PendingMutation::MergeTrainFlush { .. }
        | crate::core::PendingMutation::MergeTrainReorder { .. }
        | crate::core::PendingMutation::MergeTrainEnqueue { .. } => MutationLane::MergeTrain,
        crate::core::PendingMutation::AdmitWork { .. }
        | crate::core::PendingMutation::ReprioritizeWork { .. }
        | crate::core::PendingMutation::ResetWorkBudget { .. }
        | crate::core::PendingMutation::PromoteWorkFleet { .. }
        | crate::core::PendingMutation::CancelWork { .. } => MutationLane::Work,
        crate::core::PendingMutation::SendWindowText { .. }
        | crate::core::PendingMutation::SendWindowKeys { .. }
        | crate::core::PendingMutation::InterruptWindow { .. }
        | crate::core::PendingMutation::EnrollProject { .. }
        | crate::core::PendingMutation::RemoveProject { .. } => MutationLane::PaneProject,
        crate::core::PendingMutation::CairnCreate { .. }
        | crate::core::PendingMutation::CairnUpdateArtifact { .. }
        | crate::core::PendingMutation::CairnValidate { .. }
        | crate::core::PendingMutation::CairnDepend { .. }
        | crate::core::PendingMutation::CairnPromote { .. }
        | crate::core::PendingMutation::CairnArchive { .. } => MutationLane::Cairn,
        crate::core::PendingMutation::RenewSession { .. }
        | crate::core::PendingMutation::SubmitSlurmJob { .. }
        | crate::core::PendingMutation::LaunchSlurmCairnDag { .. }
        | crate::core::PendingMutation::CancelSlurmJob { .. }
        | crate::core::PendingMutation::RegisterHcConnection { .. }
        | crate::core::PendingMutation::RemoveHcConnection { .. } => MutationLane::SessionCluster,
        crate::core::PendingMutation::AnswerDecision { witness } => MutationLane::Decision(witness),
    }
}

async fn exec_session_or_slurm(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::RenewSession {
        witness,
        tool,
        lease_minutes,
    } = mutation
    {
        let resp =
            crate::client::renew_session_claims(ctx.base, witness, tool.as_deref(), *lease_minutes)
                .await?;
        return Ok(crate::client::act::ops::MutationOutcome::text(
            crate::core::format_renew_session_notice(&resp),
        ));
    }
    if let crate::core::PendingMutation::SubmitSlurmJob {
        witness,
        expected_rv,
    } = mutation
    {
        let job = crate::client::submit_slurm_job(ctx.base, witness, *expected_rv).await?;
        return Ok(crate::client::act::ops::MutationOutcome::text(format!(
            "Submitted Slurm job {} ({}) on {}.",
            crate::core::abbreviate_id(&job.correlation_id, 12),
            job.external_ref,
            job.partition,
        )));
    }
    if let crate::core::PendingMutation::LaunchSlurmCairnDag { witness } = mutation {
        let wave = crate::client::launch_slurm_cairn_dag(ctx.base, witness).await?;
        let message = crate::core::format_slurm_cairn_dag_launch_notice(&wave);
        return Ok(crate::client::act::ops::MutationOutcome {
            slurm_cairn_dag_wave: Some(wave),
            ..crate::client::act::ops::MutationOutcome::text(message)
        });
    }
    exec_cancel_or_hc(ctx, mutation).await
}

async fn exec_cancel_or_hc(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::CancelSlurmJob {
        witness,
        external_ref,
        reason,
    } = mutation
    {
        drop(crate::client::cancel_slurm_job(ctx.base, witness, Some(reason.as_str())).await?);
        return Ok(crate::client::act::ops::MutationOutcome::text(format!(
            "Cancelled Slurm job {} ({external_ref}).",
            crate::core::abbreviate_id(&witness.as_inner().job_id, 12),
        )));
    }
    if let crate::core::PendingMutation::RegisterHcConnection { witness, request } = mutation {
        let profile = crate::client::register_hc_connection(ctx.base, witness, request).await?;
        let msg = format!(
            "Registered hc connection '{}' (@{}).",
            profile.label, profile.owner
        );
        return Ok(crate::client::act::ops::MutationOutcome {
            registered_hc_connection: Some(profile),
            ..crate::client::act::ops::MutationOutcome::text(msg)
        });
    }
    if let crate::core::PendingMutation::RemoveHcConnection {
        witness,
        request,
        label,
    } = mutation
    {
        drop(crate::client::remove_hc_connection(ctx.base, witness, request).await?);
        let msg = format!("Removed hc connection '{label}' ({}).", request.id);
        return Ok(crate::client::act::ops::MutationOutcome {
            removed_hc_connection_id: Some(request.id.as_str().to_owned()),
            ..crate::client::act::ops::MutationOutcome::text(msg)
        });
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected session or cluster mutation variant".to_owned(),
    ))
}

pub async fn execute_mutation_for_connection(
    base_url: &str,
    mutation: &crate::core::PendingMutation,
    connection: &str,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    let base = crate::core::normalize_base_url(base_url);
    let ctx = crate::client::act::ops::MutationCtx {
        base,
        prefix: crate::core::api_prefix(base),
        connection,
    };
    match classify_lane(mutation) {
        MutationLane::HostClaim => {
            crate::client::act::fleet::exec_host_or_claim(&ctx, mutation).await
        }
        MutationLane::AttemptGate => {
            crate::client::act::fleet::exec_attempt_or_gate(&ctx, mutation).await
        }
        MutationLane::PolicyScale => {
            crate::client::act::fleet::exec_policy_or_scale(&ctx, mutation).await
        }
        MutationLane::MergeTrain => {
            crate::client::act::track::exec_merge_train(&ctx, mutation).await
        }
        MutationLane::Work => crate::client::act::track::exec_work_op(&ctx, mutation).await,
        MutationLane::PaneProject => {
            crate::client::act::track::exec_pane_or_project(&ctx, mutation).await
        }
        MutationLane::Cairn => crate::client::act::extra::exec_cairn_op(&ctx, mutation).await,
        MutationLane::SessionCluster => exec_session_or_slurm(&ctx, mutation).await,
        MutationLane::Decision(witness) => crate::client::answer_decision(ctx.base, witness).await,
    }
}
