//! Lower-half form, drawer, and scrolled screenshot helpers for live visual audit.

pub(super) fn run_lower_half_pass(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
) -> Result<(), String> {
    let theme_name = if is_dark { "dark" } else { "paper" };
    capture_machines_lower(ctx, is_dark, theme_name)?;
    capture_claims_and_mq_lower(ctx, is_dark, theme_name)?;
    capture_cairn_lower(ctx, is_dark, theme_name)?;
    capture_cairn_inspector_and_archived(ctx, is_dark, theme_name)?;
    super::film::capture_work_and_panes_lower(ctx, is_dark, theme_name)?;
    super::film::capture_editor_and_egglog_lower(ctx, is_dark, theme_name)?;
    Ok(())
}

fn capture_machines_lower(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
    theme_name: &str,
) -> Result<(), String> {
    let mut app = ctx.make_live_app(crate::core::CockpitTab::Machines, is_dark);
    app.live_policy = Some(crate::core::LivePolicyView {
        generation: 19,
        autonomous_reconcile: true,
        auto_remediate: false,
        machine_slot_overrides: std::collections::BTreeMap::from([("aspen3".to_owned(), 12)]),
    });
    app.remediation_preview = Some(crate::core::RemediationPreview {
        fingerprint: "fp_0196f8e2aabbccddeeff".to_owned(),
        action: "enqueue_repair_work".to_owned(),
        reason: "matched transient nix-eval cache miss signature".to_owned(),
    });
    app.autoscale_decision = Some(crate::core::AutoscaleDecisionView {
        pool_id: "nix-builders".to_owned(),
        action: "scale_up".to_owned(),
        delta: 2,
        current_workers: 4,
        target_workers: 6,
        reason: "queue depth 346 exceeds target under high load".to_owned(),
    });
    if app
        .snapshot
        .slurm_status
        .as_ref()
        .is_none_or(|s| s.jobs.is_empty())
    {
        if let (Some(live_slurm), Some(dense_slurm)) = (
            app.snapshot.slurm_status.as_mut(),
            ctx.dense_fallback.slurm_status.as_ref(),
        ) {
            live_slurm.jobs = dense_slurm.jobs.clone();
            live_slurm.active_jobs = live_slurm.jobs.len();
        } else {
            app.snapshot.slurm_status = ctx.dense_fallback.slurm_status.clone();
        }
    }
    if app.snapshot.finalizers.is_empty() {
        app.snapshot.finalizers = ctx.dense_fallback.finalizers.clone();
        app.snapshot.finalizer_pending_keys = ctx.dense_fallback.finalizer_pending_keys.clone();
    }
    let vp = iced::Size::new(1100.0, 2300.0);
    ctx.record_view(
        &app,
        vp,
        &format!("p1-lower machines_populated theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &app,
        vp,
        &ctx.out_dir
            .join(format!("p1_machines_lower_{theme_name}.png")),
    )
}

fn capture_claims_and_mq_lower(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
    theme_name: &str,
) -> Result<(), String> {
    let mut claims_app = ctx.make_live_app(crate::core::CockpitTab::Claims, is_dark);
    if claims_app.snapshot.tokens.is_empty() {
        claims_app.snapshot.tokens = ctx.dense_fallback.tokens.clone();
    }
    let vp_claims = iced::Size::new(1100.0, 1800.0);
    ctx.record_view(
        &claims_app,
        vp_claims,
        &format!("p1-lower claims_tokens theme={theme_name}"),
    );
    super::deck::render_app_to_png_scrolled(
        &claims_app,
        vp_claims,
        1.0,
        &ctx.out_dir
            .join(format!("p1_claims_lower_{theme_name}.png")),
    )?;

    let mut mq_app = ctx.make_live_app(crate::core::CockpitTab::MergeQueue, is_dark);
    if mq_app
        .snapshot
        .merge_train
        .as_ref()
        .is_none_or(|mt| mt.queue.is_empty())
    {
        mq_app.snapshot.merge_train = ctx.dense_fallback.merge_train.clone();
    }
    mq_app.mq_show_enqueue_form = true;
    mq_app.mq_selected_pr = mq_app
        .snapshot
        .merge_train
        .as_ref()
        .and_then(|mt| mt.queue.first().map(|e| e.pr_number))
        .or(Some(706));
    mq_app.mq_eject_confirm_open = true;
    let vp_mq = iced::Size::new(1100.0, 2300.0);
    ctx.record_view(
        &mq_app,
        vp_mq,
        &format!("p1-lower merge_queue_full theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &mq_app,
        vp_mq,
        &ctx.out_dir
            .join(format!("p1_mq_lower_full_{theme_name}.png")),
    )
}

fn capture_cairn_lower(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
    theme_name: &str,
) -> Result<(), String> {
    let mut app = ctx.make_live_app(crate::core::CockpitTab::Cairn, is_dark);
    app.cairn_show_create_form = true;
    app.project_show_enroll_form = true;
    app.projects_show_all = true;
    let vp_top = iced::Size::new(1100.0, 1200.0);
    ctx.record_view(
        &app,
        vp_top,
        &format!("p1-lower cairn_create theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &app,
        vp_top,
        &ctx.out_dir
            .join(format!("p1_cairn_create_{theme_name}.png")),
    )?;

    let vp_bot = iced::Size::new(1100.0, 1800.0);
    ctx.record_view(
        &app,
        vp_bot,
        &format!("p1-lower cairn_projects_enroll theme={theme_name}"),
    );
    super::deck::render_app_to_png_scrolled(
        &app,
        vp_bot,
        1.0,
        &ctx.out_dir
            .join(format!("p1_cairn_projects_enroll_{theme_name}.png")),
    )
}

fn capture_cairn_inspector_and_archived(
    ctx: &mut super::snap::LiveAuditCtx,
    is_dark: bool,
    theme_name: &str,
) -> Result<(), String> {
    let mut app = ctx.make_live_app(crate::core::CockpitTab::Cairn, is_dark);
    if let Some((repo, chg_id, is_archived, detail)) = &ctx.live_cairn_detail {
        app.cairn_inspected = Some((repo.clone(), chg_id.clone(), *is_archived));
        app.cairn_artifact_editor = iced::widget::text_editor::Content::with_text(&detail.proposal);
        app.cairn_detail = Some(detail.clone());
        app.cairn_validation = Some(crate::core::CairnValidationResultView {
            repository: repo.clone(),
            change_id: chg_id.clone(),
            passed: false,
            stage: detail.stage.clone(),
            errors: vec!["tasks.md has unchecked verification item".to_owned()],
            warnings: vec!["missing rollback note in design.md".to_owned()],
            task_done: 2,
            task_total: 4,
        });
    } else {
        super::super::seed::attach_cairn_inspector(&mut app);
    }
    let vp_insp = iced::Size::new(1100.0, 2000.0);
    ctx.record_view(
        &app,
        vp_insp,
        &format!("p1-lower cairn_promote_inspector theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &app,
        vp_insp,
        &ctx.out_dir
            .join(format!("p1_cairn_promote_inspector_{theme_name}.png")),
    )?;

    let mut arch_app = ctx.make_live_app(crate::core::CockpitTab::Cairn, is_dark);
    super::super::engine::dispatch(
        &mut arch_app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Archived),
    );
    let archived_feed = if ctx.live_archived.is_empty() {
        ctx.dense_fallback
            .cairn_changes
            .iter()
            .filter(|c| c.archived)
            .cloned()
            .collect()
    } else {
        ctx.live_archived.clone()
    };
    let endpoint_gen = arch_app.endpoint_gen;
    super::super::engine::dispatch(
        &mut arch_app,
        crate::shell::Message::CairnArchivedLoaded(endpoint_gen, Ok(archived_feed)),
    );
    let vp_arch = iced::Size::new(1100.0, 1200.0);
    ctx.record_view(
        &arch_app,
        vp_arch,
        &format!("p1-lower cairn_archived theme={theme_name}"),
    );
    super::deck::render_app_to_png(
        &arch_app,
        vp_arch,
        &ctx.out_dir
            .join(format!("p1_cairn_archived_{theme_name}.png")),
    )
}
