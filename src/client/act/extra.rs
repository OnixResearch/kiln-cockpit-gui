//! Compute-scale and Cairn mutation execution handlers.

pub(crate) async fn exec_compute_scale(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    input: &crate::core::ComputeScaleInput<'_>,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    crate::core::validate_compute_scale_input(input)?;
    let payload = crate::core::build_compute_scale_payload(input);
    let url = ctx.url("/compute/scale/apply");
    let val = crate::client::wire::post_json_value(ctx.base, &url, &payload).await?;
    let autoscale_decision = crate::core::parse_autoscale_decision_json(&val);
    let is_applied = val
        .pointer("/report/applied")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let provisioned = val
        .pointer("/report/provisioned")
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    let retired = val
        .pointer("/report/retired")
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    let message = match &autoscale_decision {
        Some(dec) if is_applied => format!(
            "Compute scale applied on {} ({}: {} -> {}, +{} / -{} workers).",
            dec.pool_id, dec.action, dec.current_workers, dec.target_workers, provisioned, retired,
        ),
        Some(dec) => format!(
            "Compute scale {} on {} (no provisioner change): {}",
            dec.action, dec.pool_id, dec.reason
        ),
        None => format!(
            "Compute scale apply complete on {} (applied={is_applied}, +{provisioned}/-{retired}).",
            input.pool_id
        ),
    };
    Ok(crate::client::act::ops::MutationOutcome {
        autoscale_decision,
        ..crate::client::act::ops::MutationOutcome::text(message)
    })
}

async fn exec_cairn_validate(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    witness: &crate::core::VerifiedCairnValidate,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let req =
        crate::core::build_cairn_validate_request(p.repository.as_str(), p.change_id.as_str())?;
    let url = ctx.url("/cairn/validate");
    let val = crate::client::wire::post_json_value(ctx.base, &url, &req).await?;
    let validation = crate::core::parse_cairn_validation_json(&val);
    let message = match &validation {
        Some(res) if res.passed => format!(
            "Cairn gates PASSED for '{}' ({}, {}/{} tasks).",
            res.change_id, res.stage, res.task_done, res.task_total
        ),
        Some(res) => format!(
            "Cairn gates FAILED for '{}': {} error(s), {} warning(s).",
            res.change_id,
            res.errors.len(),
            res.warnings.len()
        ),
        None => format!(
            "Validated Cairn change '{}' on {}.",
            p.change_id, p.repository
        ),
    };
    Ok(crate::client::act::ops::MutationOutcome {
        cairn_validation: validation,
        ..crate::client::act::ops::MutationOutcome::text(message)
    })
}

pub(crate) async fn exec_cairn_op(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::CairnCreate {
        witness,
        request,
        domain,
    } = mutation
    {
        let p = witness.as_inner();
        let req = crate::core::build_cairn_create_request(
            p.repository.as_str(),
            p.change_id.as_str(),
            request,
            domain.as_deref(),
        )?;
        return ctx
            .post_text(
                "/cairn/create",
                &req,
                format!(
                    "Scaffolded Cairn change '{}' on {}.",
                    p.change_id, p.repository
                ),
            )
            .await;
    }
    if let crate::core::PendingMutation::CairnUpdateArtifact {
        witness,
        expected_blake3,
    } = mutation
    {
        let p = witness.as_inner();
        let req = crate::core::build_cairn_artifact_request_cas(
            p.repository.as_str(),
            p.change_id.as_str(),
            &p.artifact,
            &p.content,
            expected_blake3.clone(),
        )?;
        return ctx
            .post_text(
                "/cairn/artifact",
                &req,
                format!(
                    "Saved Cairn '{}.md' on {} ({}).",
                    p.artifact, p.repository, p.change_id
                ),
            )
            .await;
    }
    if let crate::core::PendingMutation::CairnValidate { witness } = mutation {
        return exec_cairn_validate(ctx, witness).await;
    }
    exec_cairn_lifecycle(ctx, mutation).await
}

async fn exec_cairn_lifecycle(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::CairnDepend { witness } = mutation {
        let p = witness.as_inner();
        let action = if p.add { "add" } else { "remove" };
        let req = crate::core::build_cairn_depend_request(
            p.repository.as_str(),
            p.change_id.as_str(),
            p.dependency.as_str(),
            action,
        )?;
        let verb = if p.add { "Added" } else { "Removed" };
        let label = format!("{verb} dependency '{}' on {} ({}).", p.dependency, p.repository, p.change_id);
        return ctx.post_text("/cairn/depend", &req, label).await;
    }
    if let crate::core::PendingMutation::CairnPromote {
        witness,
        interactive,
        permitted_paths,
    } = mutation
    {
        return exec_cairn_promote(ctx, witness, *interactive, permitted_paths).await;
    }
    if let crate::core::PendingMutation::CairnArchive { witness, reason } = mutation {
        let p = witness.as_inner();
        let req = crate::core::build_cairn_archive_request(
            p.repository.as_str(),
            p.change_id.as_str(),
            reason.as_deref(),
        )?;
        let label = format!("Archived Cairn change '{}' on {}.", p.change_id, p.repository);
        return ctx.post_text("/cairn/archive", &req, label).await;
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected Cairn mutation variant".to_owned(),
    ))
}

async fn exec_cairn_promote(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    witness: &kiln_fleet_core::action_witnesses::VerifiedCairnPromote,
    is_interactive: bool,
    permitted_paths: &[String],
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    let p = witness.as_inner();
    let req = crate::core::build_cairn_promote_request(&crate::core::CairnPromoteSpec {
        repository: p.repository.as_str(),
        change_id: p.change_id.as_str(),
        priority: p.priority.get(),
        is_interactive,
        permitted_paths,
        budget_attempts: p.budget_attempts.get(),
    })?;
    let label = format!(
        "Promoted Cairn change '{}' on {} to work queue (P{}).",
        p.change_id,
        p.repository,
        p.priority.get()
    );
    ctx.post_text("/cairn/promote", &req, label).await
}
