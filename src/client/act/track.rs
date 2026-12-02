//! Merge-train, work queue, window, and project mutation handlers.

pub(crate) async fn exec_merge_train(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::MergeTrainPause { witness, reason } = mutation {
        let effective_reason = reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(Some("paused from kiln-cockpit-gui"));
        let req = crate::core::build_merge_train_pause_request(
            Some(&witness.as_inner().actor),
            effective_reason,
        );
        return ctx
            .post_text("/merge-train/pause", &req, "Merge train paused.".to_owned())
            .await;
    }
    if let crate::core::PendingMutation::MergeTrainResume { witness } = mutation {
        let req = crate::core::build_merge_train_resume_request(Some(&witness.as_inner().actor));
        let label = "Merge train resumed.".to_owned();
        return ctx.post_text("/merge-train/resume", &req, label).await;
    }
    if let crate::core::PendingMutation::MergeTrainDequeue {
        witness, reason, ..
    } = mutation
    {
        let p = witness.as_inner();
        let req = crate::core::build_merge_train_dequeue_request(
            p.pr_number,
            Some(&p.actor),
            Some(reason.as_str()),
        );
        let label = format!("Dequeued PR #{} from merge train.", p.pr_number);
        return ctx.post_text("/merge-train/dequeue", &req, label).await;
    }
    exec_merge_train_batch(ctx, mutation).await
}

async fn exec_merge_train_batch(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::MergeTrainFlush { witness, actor } = mutation {
        let msg = crate::client::flush_merge_train(ctx.base, witness, actor.as_deref()).await?;
        return Ok(crate::client::act::ops::MutationOutcome::text(msg));
    }
    if let crate::core::PendingMutation::MergeTrainReorder { witness } = mutation {
        let msg = crate::client::reorder_merge_train(ctx.base, witness).await?;
        return Ok(crate::client::act::ops::MutationOutcome::text(msg));
    }
    if let crate::core::PendingMutation::MergeTrainEnqueue {
        witness,
        change_id,
        author,
        last_green_ms,
        touched_paths,
    } = mutation
    {
        let msg = crate::client::enqueue_merge_train(
            ctx.base,
            witness,
            &crate::client::EnqueueMergeTrainMeta {
                change_id: change_id.as_deref(),
                author,
                last_green_ms: *last_green_ms,
                touched_paths,
            },
        )
        .await?;
        return Ok(crate::client::act::ops::MutationOutcome::text(msg));
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected merge train mutation variant".to_owned(),
    ))
}

pub(crate) async fn exec_work_op(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::AdmitWork {
        witness,
        requested_outcome,
        permitted_paths,
        interactive,
    } = mutation
    {
        let p = witness.as_inner();
        let req = crate::core::build_admit_work_request(&crate::core::AdmitWorkSpec {
            repository: p.repository.as_str(),
            title: &p.title,
            requested_outcome,
            priority: u64::from(p.priority.get()),
            permitted_paths,
            is_interactive: *interactive,
            budget_attempts: p.budget_attempts.get(),
        })?;
        let label = format!("Admitted work '{}' on {} (P{}).", p.title, p.repository, p.priority.get());
        return ctx.post_text("/work/admit", &req, label).await;
    }
    if let crate::core::PendingMutation::ReprioritizeWork {
        witness,
        title,
        expected_rv,
    } = mutation
    {
        let p = witness.as_inner();
        let (path, req) = crate::core::build_reprioritize_work_typed_cas(
            p.work_id.as_str(),
            u64::from(p.target_priority.get()),
            *expected_rv,
        )?;
        let label = format!("Reprioritized '{title}' to P{}.", p.target_priority.get());
        return ctx.post_text(&path, &req, label).await;
    }
    exec_work_lifecycle(ctx, mutation).await
}

async fn exec_work_lifecycle(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::ResetWorkBudget {
        witness,
        title,
        add_attempts,
    } = mutation
    {
        let (path, req) = crate::core::build_reset_work_budget_typed(
            witness.as_inner().work_id.as_str(),
            *add_attempts,
        )?;
        let label = format!("Added +{add_attempts} attempts to '{title}' budget.");
        return ctx.post_text(&path, &req, label).await;
    }
    if let crate::core::PendingMutation::PromoteWorkFleet {
        witness,
        title,
        interactive,
    } = mutation
    {
        let (path, req) = crate::core::build_promote_work_fleet_typed(
            witness.as_inner().work_id.as_str(),
            *interactive,
        )?;
        let label = if *interactive {
            format!("Promoted '{title}' to Fleet interactive dispatch.")
        } else {
            format!("Moved '{title}' to Lattice batch dispatch.")
        };
        return ctx.post_text(&path, &req, label).await;
    }
    if let crate::core::PendingMutation::CancelWork {
        witness,
        title,
        reason,
    } = mutation
    {
        let (path, req) =
            crate::core::build_cancel_work_typed(witness.as_inner().work_id.as_str(), reason)?;
        return ctx.post_text(&path, &req, format!("Cancelled work '{title}'.")).await;
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected work mutation variant".to_owned(),
    ))
}

pub(crate) async fn exec_pane_or_project(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::SendWindowText { witness } = mutation {
        let p = witness.as_inner();
        let text = p.text.as_deref().unwrap_or("");
        let (path, req) = crate::core::build_window_send_typed_for_connection(
            p.machine.as_str(),
            p.pane_id.as_str(),
            text,
            ctx.connection,
        )?;
        return ctx
            .post_text(
                &path,
                &req,
                format!("Sent text to {}:{}.", p.machine, p.pane_id),
            )
            .await;
    }
    if let crate::core::PendingMutation::SendWindowKeys { witness, keys } = mutation {
        let p = witness.as_inner();
        let (path, req) = crate::core::build_window_keys_typed_for_connection(
            p.machine.as_str(),
            p.pane_id.as_str(),
            keys,
            ctx.connection,
        )?;
        return ctx
            .post_text(
                &path,
                &req,
                format!(
                    "Sent keys [{}] to {}:{}.",
                    keys.join(" "),
                    p.machine,
                    p.pane_id
                ),
            )
            .await;
    }
    if let crate::core::PendingMutation::InterruptWindow { witness } = mutation {
        let p = witness.as_inner();
        let (path, body) = crate::core::build_window_interrupt_request_for_connection(
            p.machine.as_str(),
            p.pane_id.as_str(),
            ctx.connection,
        )?;
        return ctx
            .post_text(
                &path,
                &body,
                format!("Interrupted {}:{}.", p.machine, p.pane_id),
            )
            .await;
    }
    exec_project_op(ctx, mutation).await
}

async fn exec_project_op(
    ctx: &crate::client::act::ops::MutationCtx<'_>,
    mutation: &crate::core::PendingMutation,
) -> Result<crate::client::act::ops::MutationOutcome, crate::client::base::MutationError> {
    if let crate::core::PendingMutation::EnrollProject {
        witness,
        mode,
        expected_rv,
    } = mutation
    {
        let p = witness.as_inner();
        let req = crate::core::build_enroll_project_request_cas(
            p.repository.as_str(),
            &p.project,
            p.checkout.as_deref(),
            mode,
            *expected_rv,
        )?;
        return ctx
            .post_text(
                "/projects/enroll",
                &req,
                format!(
                    "Enrolled project '{}' ({}, {mode}).",
                    p.project, p.repository
                ),
            )
            .await;
    }
    if let crate::core::PendingMutation::RemoveProject {
        witness,
        cancel_queued_work,
        expected_rv,
    } = mutation
    {
        let repo = witness.as_inner().repository.as_str();
        let req =
            crate::core::build_remove_project_request_cas(repo, *cancel_queued_work, *expected_rv)?;
        return ctx
            .post_text(
                "/projects/remove",
                &req,
                format!("Removed dynamic project '{repo}'."),
            )
            .await;
    }
    Err(crate::client::base::MutationError::Message(
        "Unexpected window or project mutation variant".to_owned(),
    ))
}
