//! Incremental watch batch, mutation conflict, modal Escape, and Slurm actions for explorer.

pub(super) fn apply_escape_modal_step(
    app: &mut crate::shell::CockpitApp,
    viewport: iced::Size,
    step_meta: (u64, usize),
    tags: &super::super::engine::model::WidgetTags,
    violations: &mut Vec<super::super::engine::model::Violation>,
) {
    let (seed, step) = step_meta;
    let peer_auth = super::peer_admin_auth();
    if let Ok(witness) = crate::core::prove_dispatch_toggle(&peer_auth, "running", true) {
        super::super::engine::dispatch(
            app,
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::DispatchPause {
                witness,
            }),
        );
    }
    let ctx = format!(
        "seed={seed:#x} step={step}-modal tab={} {}x{}",
        app.tab.as_str(),
        viewport.width as u32,
        viewport.height as u32
    );
    super::push_violations(
        violations,
        super::super::engine::verify::inspect_app_view(app, viewport, tags, &ctx),
    );
    let was_rio_focused = app.rio_focused;
    app.rio_focused = false;
    super::super::engine::dispatch(
        app,
        crate::shell::Message::KeyPressed(
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            iced::keyboard::Modifiers::empty(),
        ),
    );
    app.rio_focused = was_rio_focused;
    if app.pending.is_some() {
        super::push_one_violation(
            violations,
            super::super::engine::model::ViolationKind::BehavioralInvariant,
            ctx,
            "Esc failed to close pending mutation confirmation modal".to_owned(),
        );
    }
}

pub(super) fn apply_watch_and_mutation_action(
    app: &mut crate::shell::CockpitApp,
    rng: &mut super::super::engine::geom::XorShift64,
    step_meta: (u64, usize, usize),
    violations: &mut Vec<super::super::engine::model::Violation>,
) {
    let (seed, step, action) = step_meta;
    match action {
        23 => {
            let next_rv = app.last_watch_rv.saturating_add(1);
            let ep_gen = app.endpoint_gen;
            let batch = build_watch_batch(rng.pick(5), next_rv, step);
            super::super::engine::dispatch(
                app,
                crate::shell::Message::WatchChecked(
                    ep_gen,
                    crate::client::WatchStepOutcome::Batch(batch),
                ),
            );
            app.loading = false;
            app.gauges.step(crate::core::TARGET_FRAME_SECS);
        }
        24 | 25 => apply_conflict_or_outcome(app, action == 24),
        26 => apply_provider_and_slurm_action(app, rng),
        _ => check_blank_finalizer_witness(app, seed, step, violations),
    }
}

fn apply_conflict_or_outcome(app: &mut crate::shell::CockpitApp, is_conflict: bool) {
    let ep_gen = app.endpoint_gen;
    if is_conflict {
        super::super::engine::dispatch(
            app,
            crate::shell::Message::MutationFinished(
                ep_gen,
                Err(crate::client::MutationError::Conflict(
                    crate::core::ConflictBanner {
                        kind: crate::core::ConflictKind::FleetCas,
                        title: "CONFLICT 409".to_owned(),
                        detail: "CAS revision mismatch during randomized step".to_owned(),
                        current_rv: Some(48_925),
                        current_blake3: None,
                        holder: None,
                    },
                )),
            ),
        );
        super::super::engine::dispatch(app, crate::shell::Message::DismissConflict);
    } else {
        super::super::engine::dispatch(
            app,
            crate::shell::Message::MutationFinished(
                ep_gen,
                Ok(crate::client::MutationOutcome {
                    message: "Action completed cleanly.".to_owned(),
                    live_policy: None,
                    autoscale_decision: None,
                    cairn_validation: None,
                    slurm_cairn_dag_wave: None,
                    registered_hc_connection: None,
                    removed_hc_connection_id: None,
                }),
            ),
        );
        app.loading = false;
    }
}

fn apply_provider_and_slurm_action(
    app: &mut crate::shell::CockpitApp,
    rng: &mut super::super::engine::geom::XorShift64,
) {
    let provider = match rng.pick(5) {
        0 => crate::core::AutoscaleProviderKind::MicroVmPool,
        1 => crate::core::AutoscaleProviderKind::Slurm,
        2 => crate::core::AutoscaleProviderKind::CloudApi,
        3 => crate::core::AutoscaleProviderKind::BareMetalWake,
        _ => crate::core::AutoscaleProviderKind::DryRun,
    };
    super::super::engine::dispatch(
        app,
        crate::shell::Message::SelectComputeScaleProvider(provider),
    );
    super::super::engine::dispatch(app, crate::shell::Message::SlurmCpusChanged("0".to_owned()));
    super::super::engine::dispatch(app, crate::shell::Message::SubmitSlurmJobForm);
}

fn check_blank_finalizer_witness(
    app: &mut crate::shell::CockpitApp,
    seed: u64,
    step: usize,
    violations: &mut Vec<super::super::engine::model::Violation>,
) {
    super::super::engine::dispatch(
        app,
        crate::shell::Message::FinalizerReasonChanged("   ".to_owned()),
    );
    let auth = app.caller_auth_context();
    if crate::core::prove_finalizer_force_clear(
        &auth,
        &kiln_fleet_core::action_witnesses::FinalizerForceClearInput {
            attempt_id: "att_stuck_0196f8a1b2c3",
            phase: "finalizer_stuck",
            pending: &["worktree_pruned"],
            key: "worktree_pruned",
            reason: "   ",
        },
    )
    .is_ok()
    {
        super::push_one_violation(
            violations,
            super::super::engine::model::ViolationKind::BehavioralInvariant,
            format!("seed={seed:#x} step={step}"),
            "blank finalizer reason minted a VerifiedFinalizerForceClear".to_owned(),
        );
    }
    super::super::engine::dispatch(app, crate::shell::Message::DismissNotice);
}

fn build_watch_batch(variant: usize, next_rv: u64, step: usize) -> crate::core::WatchPollBatch {
    match variant {
        0 => crate::core::WatchPollBatch {
            head_rv: next_rv,
            bookmark_rv: next_rv,
            events: vec![crate::core::WatchEventFrame {
                rv: next_rv,
                kind: "bookmark".to_owned(),
                resource: "bookmark".to_owned(),
                key: "bookmark".to_owned(),
                payload_json: None,
            }],
            resync_required: false,
        },
        1 => crate::core::WatchPollBatch {
            head_rv: next_rv,
            bookmark_rv: next_rv,
            events: vec![crate::core::WatchEventFrame {
                rv: next_rv,
                kind: "added".to_owned(),
                resource: "claim".to_owned(),
                key: format!("fuzz_claim_{next_rv:054x}"),
                payload_json: Some(format!(
                    r#"{{"identity":"fuzz_claim_{next_rv:054x}","scope":{{"target":{{"repository":"onixresearch/kiln"}},"path":{{"path":"crates/kiln-fleet"}}}},"holder":{{"tool":"omp","host":"aspen3","session":"fuzz-sess"}},"purpose":"fuzz delta {next_rv}","fence":{next_rv},"expires_ms":1900000000000,"state":"open"}}"#
                )),
            }],
            resync_required: false,
        },
        2 => crate::core::WatchPollBatch {
            head_rv: next_rv,
            bookmark_rv: next_rv,
            events: vec![crate::core::WatchEventFrame {
                rv: next_rv,
                kind: "modified".to_owned(),
                resource: "machine_scheduling".to_owned(),
                key: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
                payload_json: Some(if step.is_multiple_of(2) {
                    r#"{"Paused":{"reason":"fuzz maintenance","since_ms":1,"drain_deadline_ms":2}}"#
                        .to_owned()
                } else {
                    "\"Active\"".to_owned()
                }),
            }],
            resync_required: false,
        },
        3 => crate::core::WatchPollBatch {
            head_rv: next_rv,
            bookmark_rv: next_rv,
            events: vec![crate::core::WatchEventFrame {
                rv: next_rv,
                kind: "modified".to_owned(),
                resource: "machine_drift".to_owned(),
                key: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
                payload_json: Some(
                    r#"{"machine":"aspen3-gpu-cluster-node-us-east-01","status":{"conditions":[{"kind":"ready","status":"true","observed_generation":1,"reason":"ok"}]},"drift":{"state":"in_sync"}}"#
                        .to_owned(),
                ),
            }],
            resync_required: false,
        },
        _ => crate::core::WatchPollBatch {
            head_rv: 0,
            bookmark_rv: 0,
            events: Vec::new(),
            resync_required: true,
        },
    }
}
