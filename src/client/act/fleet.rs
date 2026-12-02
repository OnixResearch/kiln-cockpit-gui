//! Host, claim, attempt, governance, remediation, and compute-scale mutation handlers.

pub(crate) fn exec_host_or_claim(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::DrainMachine { witness } = mutation {
        let p = witness.as_inner();
        let (path, body) =
            crate::core::build_drain_machine_request(p.machine.as_str(), p.draining)?;
        let label = if p.draining {
            format!("Drained host {}.", p.machine)
        } else {
            format!("Undrained host {}.", p.machine)
        };
        return ctx.post_text(&path, &body, label);
    }
    if let crate::core::PendingMutation::PauseMachine { witness, reason } = mutation {
        let msg = crate::client::pause_machine(ctx.base, witness, reason)?;
        return Ok(crate::client::act::ops::MutationOutcome::text(msg));
    }
    if let crate::core::PendingMutation::ResumeMachine { witness } = mutation {
        let msg = crate::client::resume_machine(ctx.base, witness)?;
        return Ok(crate::client::act::ops::MutationOutcome::text(msg));
    }
    if let crate::core::PendingMutation::DispatchPause { witness } = mutation {
        let is_paused = witness.as_inner().pause;
        let path = if is_paused {
            "/dispatch/pause"
        } else {
            "/dispatch/resume"
        };
        let label = if is_paused {
            "Fleet dispatch paused.".to_owned()
        } else {
            "Fleet dispatch resumed.".to_owned()
        };
        return ctx.post_text(
            path,
            &serde_json::json!({ "reason": "kiln-cockpit-gui operator action" }),
            label,
        );
    }
    if let crate::core::PendingMutation::RenewClaim { witness, scope } = mutation {
        return exec_renew_claim(ctx, witness, scope);
    }
    if let crate::core::PendingMutation::ReleaseClaim { witness, scope } = mutation {
        return exec_release_claim(ctx, witness, scope);
    }
    if let crate::core::PendingMutation::ForceClearFinalizer { witness } = mutation {
        let msg = crate::client::force_clear_finalizer(ctx.base, witness)?;
        return Ok(crate::client::act::ops::MutationOutcome::text(msg));
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected host or claim mutation variant".to_owned(),
    ))
}

fn exec_renew_claim(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    witness: &crate::core::VerifiedClaimRenew,
    scope: &str,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let (path, body, renew_minutes) =
        crate::core::build_renew_claim_request(p.identity.as_str(), p.fence, scope)?;
    let url = ctx.url(&path);
    let val = crate::client::wire::post_json_value(ctx.agent, ctx.base, &url, &body)?;
    crate::core::check_claim_mutation_outcome("renewed", &val)?;
    let bumped = crate::core::parse_renew_claim_bumped_fence(&val);
    Ok(crate::client::act::ops::MutationOutcome::text(
        crate::core::format_renew_claim_notice(scope, p.fence, bumped, renew_minutes),
    ))
}

fn exec_release_claim(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    witness: &crate::core::VerifiedClaimRelease,
    scope: &str,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let (path, body) = crate::core::build_release_claim_request(p.identity.as_str(), p.fence)?;
    let url = ctx.url(&path);
    let val = crate::client::wire::post_json_value(ctx.agent, ctx.base, &url, &body)?;
    crate::core::check_claim_mutation_outcome("released", &val)?;
    Ok(crate::client::act::ops::MutationOutcome::text(format!(
        "Released claim {scope}."
    )))
}

pub(crate) fn exec_attempt_or_gate(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::PromptAttempt {
        witness,
        agent_name,
    } = mutation
    {
        let p = witness.as_inner();
        let (path, body) = crate::core::build_attempt_prompt_request(&p.attempt_id, &p.text)?;
        return ctx.post_text(&path, &body, format!("Sent prompt to {agent_name}."));
    }
    if let crate::core::PendingMutation::InterruptAttempt {
        witness,
        agent_name,
    } = mutation
    {
        let (path, body) =
            crate::core::build_attempt_interrupt_request(&witness.as_inner().attempt_id)?;
        return ctx.post_text(&path, &body, format!("Interrupted agent {agent_name}."));
    }
    if let crate::core::PendingMutation::RevokeToken { witness } = mutation {
        let token_id = &witness.as_inner().token_id;
        let (path, body) = crate::core::build_revoke_token_request(token_id)?;
        return ctx.post_text(&path, &body, format!("Revoked API token {token_id}."));
    }
    if let crate::core::PendingMutation::DecidePrApproval { witness } = mutation {
        let p = witness.as_inner();
        let (path, body) = crate::core::build_decide_pr_approval_request(
            &p.approval_id,
            &p.candidate_id,
            p.approve,
            p.reason.as_deref(),
        )?;
        let label = if p.approve {
            format!("Approved PR gate {}.", p.approval_id)
        } else {
            format!("Rejected PR gate {}.", p.approval_id)
        };
        return ctx.post_text(&path, &body, label);
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected attempt or gate mutation variant".to_owned(),
    ))
}

pub(crate) fn exec_policy_or_scale(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::ReloadConfig {
        witness: _,
        machine_slot,
        autonomous_reconcile,
        auto_remediate,
        reload_from_disk,
    } = mutation
    {
        return exec_reload_config(
            ctx,
            machine_slot.as_ref(),
            *autonomous_reconcile,
            *auto_remediate,
            *reload_from_disk,
        );
    }
    if let crate::core::PendingMutation::ApplyRemediation {
        witness: _,
        repository,
        branch,
        revision,
        candidate_id,
        gate_name,
        error_summary,
    } = mutation
    {
        return exec_remediation(
            ctx,
            &crate::core::RemediateApplySpec {
                repository,
                branch,
                revision,
                candidate_id,
                gate_name,
                error_summary,
            },
        );
    }
    if let crate::core::PendingMutation::ApplyComputeScale {
        witness,
        min_workers,
        max_workers,
        queue_depth,
        active_workers,
        idle_workers,
        pressure_permille,
    } = mutation
    {
        let p = witness.as_inner();
        let input = crate::core::ComputeScaleInput {
            pool_id: &p.pool_id,
            provider: crate::core::compute_provider_wire_str(p.provider),
            min_workers: *min_workers,
            max_workers: *max_workers,
            queue_depth: *queue_depth,
            active_workers: *active_workers,
            idle_workers: *idle_workers,
            pressure_permille: *pressure_permille,
        };
        return crate::client::act::extra::exec_compute_scale(ctx, &input);
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected policy or scale mutation variant".to_owned(),
    ))
}

fn exec_reload_config(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    machine_slot: Option<&(String, u32)>,
    autonomous_reconcile: Option<bool>,
    auto_remediate: Option<bool>,
    reload_from_disk: bool,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    let body = crate::core::build_reload_config_payload(
        machine_slot,
        autonomous_reconcile,
        auto_remediate,
        reload_from_disk,
    )?;
    let url = ctx.url("/config/reload");
    let val = crate::client::wire::post_json_value(ctx.agent, ctx.base, &url, &body)?;
    let live_policy = crate::core::parse_live_policy_json(&val);
    let message = match &live_policy {
        Some(policy) => format!(
            "Live policy reloaded (gen {}, autonomous_reconcile={}, auto_remediate={}, overrides={}).",
            policy.generation,
            policy.autonomous_reconcile,
            policy.auto_remediate,
            policy.machine_slot_overrides.len(),
        ),
        None => "Live policy reloaded.".to_owned(),
    };
    Ok(crate::client::act::ops::MutationOutcome {
        live_policy,
        ..crate::client::act::ops::MutationOutcome::text(message)
    })
}

fn exec_remediation(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    spec: &crate::core::RemediateApplySpec<'_>,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    let payload = crate::core::build_remediate_apply_payload(spec)?;
    let url = ctx.url("/remediate/apply");
    let val = crate::client::wire::post_json_value(ctx.agent, ctx.base, &url, &payload)?;
    let is_enqueued = val
        .get("enqueued")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let message = if is_enqueued {
        let attempt_key = val
            .get("attempt_key")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("enqueued");
        format!("Remediation enqueued ({attempt_key}).")
    } else if let Some(preview) = crate::core::parse_remediation_plan_json(&val) {
        format!(
            "Remediation {}: {} ({})",
            preview.action, preview.reason, preview.fingerprint
        )
    } else {
        "Remediation apply processed.".to_owned()
    };
    Ok(crate::client::act::ops::MutationOutcome::text(message))
}
