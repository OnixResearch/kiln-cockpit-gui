//! Merge-train header status bar, auto-flush countdown, and pause/resume/flush controls.

pub(crate) struct HeaderPanelSpec<'a> {
    pub(crate) mt: &'a crate::core::MergeTrainStatusView,
    pub(crate) can_mutate: bool,
    pub(crate) batch_wait_ms: u64,
    pub(crate) max_fifo_skips: u32,
    pub(crate) actor: Option<String>,
}

/// Returns `true` when the merge train is not paused/bisecting, has no active batch or
/// queued PRs, and has an empty/`pending` target base SHA.
#[must_use]
pub(crate) fn is_merge_train_idle(mt: &crate::core::MergeTrainStatusView) -> bool {
    let base_pending = mt
        .target_base_sha
        .as_deref()
        .map(str::trim)
        .is_none_or(|s| s.is_empty() || s.eq_ignore_ascii_case("pending"));
    !mt.paused
        && mt.bisect.is_none()
        && !mt.active_batch_is_bisect
        && mt.active_batch.is_none()
        && mt.active_batch_id.is_none()
        && mt.queue.is_empty()
        && base_pending
}

/// Count `(passed, total)` recent Lattice gate runs from `fleet_pulse.lattice_runs`.
#[must_use]
pub(crate) fn summarize_lattice_verdicts(
    pulse: Option<&crate::core::FleetPulseSnapshot>,
) -> (usize, usize) {
    let Some(runs) = pulse.map(|fp| fp.lattice_runs.as_slice()) else {
        return (0, 0);
    };
    let passed = runs
        .iter()
        .filter(|r| r.verdict_tone() == crate::core::SignalTone::Success)
        .count();
    (passed, runs.len())
}

pub(crate) fn build_header_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: &HeaderPanelSpec<'a>,
) -> iced::Element<'a, crate::shell::Message> {
    let mt = spec.mt;
    let top_row = build_status_row(app, p, mt, spec.can_mutate, spec.max_fifo_skips);
    let countdown_line = build_countdown_line(p, mt, spec.batch_wait_ms);
    let action_items = build_action_items(app, p, spec);

    let mut body = iced::widget::column![
        top_row,
        countdown_line,
        crate::views::wrap_row(action_items)
            .spacing(8.0)
            .line_spacing(6.0),
    ]
    .spacing(8);

    if mt.paused && (mt.paused_by.is_some() || mt.paused_reason.is_some()) {
        let by = mt.paused_by.as_deref().unwrap_or("operator");
        let reason_suffix = mt
            .paused_reason
            .as_deref()
            .map(|r| format!("  ·  {r}"))
            .unwrap_or_default();
        body = body.push(
            iced::widget::text(format!("PAUSED BY {by}{reason_suffix}"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.warning),
        );
    }

    iced::widget::container(body)
        .padding([12, 16])
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

fn build_status_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    mt: &crate::core::MergeTrainStatusView,
    can_mutate: bool,
    max_fifo_skips: u32,
) -> iced::Element<'a, crate::shell::Message> {
    let repo_label = mt.repository.as_deref().unwrap_or("unassigned");
    let is_idle = is_merge_train_idle(mt);

    let status_badge = if mt.paused {
        crate::views::signal_badge(p, crate::theme::SignalTone::Warning, "PAUSED".to_owned())
    } else if mt.bisect.is_some() || mt.active_batch_is_bisect {
        crate::views::signal_badge(p, crate::theme::SignalTone::Warning, "BISECT".to_owned())
    } else if is_idle {
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Success,
            "IDLE · READY FOR PRs".to_owned(),
        )
    } else {
        crate::views::signal_badge(p, crate::theme::SignalTone::Success, "ACTIVE".to_owned())
    };

    let policy_label = match mt.policy.as_ref().map(|pol| pol.grouping_mode.as_str()) {
        Some(mode) if mode.eq_ignore_ascii_case("strict_fifo") => "STRICT FIFO".to_owned(),
        _ => format!("CONFLICT-AWARE · SKIPS<={max_fifo_skips}"),
    };

    let mut left_items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        iced::widget::text(format!("{repo_label} -> {}", mt.target_branch))
            .font(crate::views::FONT_MONO_BOLD)
            .size(13)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    ];
    if !is_idle {
        let base_sha = mt.target_base_sha.as_deref().map_or_else(
            || "pending".to_owned(),
            |s| crate::core::abbreviate_id(s, 8),
        );
        left_items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("BASE {base_sha}"),
        ));
    }
    left_items.push(status_badge);
    left_items.push(crate::views::signal_badge(
        p,
        crate::theme::SignalTone::Info,
        policy_label,
    ));

    if is_idle {
        let enrolled_repos = app.snapshot.projects.len();
        let (lattice_passed, lattice_total) =
            summarize_lattice_verdicts(app.snapshot.fleet_pulse.as_ref());
        left_items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("{enrolled_repos} ENROLLED REPOS"),
        ));
        let lattice_tone = if lattice_total == 0 {
            crate::theme::SignalTone::Queued
        } else if lattice_passed == lattice_total {
            crate::theme::SignalTone::Success
        } else {
            crate::theme::SignalTone::Warning
        };
        let lattice_label = if lattice_total > 0 {
            format!("{lattice_passed}/{lattice_total} LATTICE GATES PASS")
        } else {
            "0 LATTICE GATES".to_owned()
        };
        left_items.push(crate::views::signal_badge(p, lattice_tone, lattice_label));
    }

    let mut row = iced::widget::row![
        crate::views::wrap_row(left_items)
            .spacing(8.0)
            .line_spacing(4.0),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    if !can_mutate {
        row = row.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            "READ-ONLY".to_owned(),
        ));
    }
    row.into()
}

fn build_countdown_line<'a>(
    p: crate::theme::KilnPalette,
    mt: &crate::core::MergeTrainStatusView,
    batch_wait_ms: u64,
) -> iced::Element<'a, crate::shell::Message> {
    let countdown_text = match &mt.next_batch_preview {
        Some(pv) if pv.flush_ready => format!(
            "NEXT AUTO-FLUSH: READY NOW (window {})",
            crate::core::format_compact_duration_ms(batch_wait_ms)
        ),
        Some(pv) => format!(
            "NEXT AUTO-FLUSH: {} (of {})",
            crate::core::format_compact_duration_ms(pv.wait_remaining_ms),
            crate::core::format_compact_duration_ms(batch_wait_ms),
        ),
        None => format!(
            "NEXT AUTO-FLUSH: IDLE (window {})",
            crate::core::format_compact_duration_ms(batch_wait_ms)
        ),
    };
    let countdown_color = match &mt.next_batch_preview {
        Some(pv) if pv.flush_ready => p.success,
        Some(_) => p.foreground,
        None => p.muted_foreground,
    };

    iced::widget::text(countdown_text)
        .font(crate::views::FONT_MONO_BOLD)
        .size(11)
        .color(countdown_color)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .width(iced::Length::Fill)
        .into()
}

fn prove_flush_message(
    auth: &crate::core::CallerAuthContext<'_>,
    spec: &HeaderPanelSpec<'_>,
) -> Option<crate::shell::Message> {
    let mt = spec.mt;
    let has_active_batch = mt.active_batch.is_some() || mt.active_batch_id.is_some();
    let has_bisect = mt.bisect.is_some() || mt.bisect_phase.is_some() || mt.active_batch_is_bisect;
    let has_target_base_sha = mt
        .target_base_sha
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let queued_len = u64::try_from(mt.queue.len()).ok()?;
    crate::core::prove_merge_train_flush(
        auth,
        &kiln_fleet_core::action_witnesses::MergeTrainFlushInput {
            paused: mt.paused,
            has_active_batch,
            has_bisect,
            queued_len,
            has_target_base_sha,
        },
    )
    .ok()
    .filter(|_| spec.actor.is_some())
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::MergeTrainFlush {
            witness,
            actor: spec.actor.clone(),
        })
    })
}

fn build_action_items<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: &HeaderPanelSpec<'a>,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    let auth = app.caller_auth_context();
    let flush_action = prove_flush_message(&auth, spec);
    let mut action_items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(4);
    if spec.can_mutate && !spec.mt.paused {
        action_items.push(
            iced::widget::text_input("Pause reason (optional)…", &app.mq_pause_reason)
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::MergeQueuePauseReasonChanged)
                .padding([5, 8])
                .size(11)
                .width(iced::Length::Fixed(240.0))
                .into(),
        );
    }

    let enqueue_label = if app.mq_show_enqueue_form {
        "- ENQUEUE PR"
    } else {
        "+ ENQUEUE PR"
    };
    action_items.push(
        iced::widget::button(
            iced::widget::text(enqueue_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.mq_show_enqueue_form,
        ))
        .padding([6, 10])
        .on_press_maybe(
            spec.can_mutate
                .then_some(crate::shell::Message::ToggleMergeQueueEnqueueForm),
        )
        .into(),
    );
    action_items.push(
        iced::widget::button(
            iced::widget::text("FLUSH BATCH")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([6, 10])
        .on_press_maybe(flush_action)
        .into(),
    );
    action_items.push(build_pause_resume_button(app, p, spec, &auth));
    action_items
}

fn build_pause_resume_button<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: &HeaderPanelSpec<'a>,
    auth: &crate::core::CallerAuthContext<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let mt = spec.mt;
    let actor_str = spec.actor.as_deref().unwrap_or("");
    if mt.paused {
        let resume_action = crate::core::prove_merge_train_resume(auth, actor_str, mt.paused)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(
                    crate::core::PendingMutation::MergeTrainResume { witness },
                )
            });
        return iced::widget::button(
            iced::widget::text("RESUME TRAIN")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 11])
        .on_press_maybe(resume_action)
        .into();
    }

    let trimmed = app.mq_pause_reason.trim();
    let pause_reason_val = (!trimmed.is_empty()).then(|| trimmed.to_owned());
    let pause_action = crate::core::prove_merge_train_pause(auth, actor_str, mt.paused)
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::MergeTrainPause {
                witness,
                reason: pause_reason_val,
            })
        });
    iced::widget::button(
        iced::widget::text("PAUSE TRAIN")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::danger_button_style(p))
    .padding([6, 11])
    .on_press_maybe(pause_action)
    .into()
}
