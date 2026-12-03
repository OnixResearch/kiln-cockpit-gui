//! Per-card action controls for Cairn lifecycle changes.

fn slurm_controls<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    change: &'a crate::core::CairnChangeSummaryView,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(2);
    let verdict = crate::core::evaluate_cairn_dag_launchability(
        &app.snapshot.cairn_changes,
        &change.repository,
        Some(&change.change_id),
    );
    if verdict.is_launchable() {
        let can_launch = !app.slurm_cairn_dag_inflight
            && app
                .prove_slurm_cairn_dag_launch_for(&change.repository, Some(&change.change_id))
                .is_ok();
        let active_agent = app.slurm_cairn_dag_form.agent_kind.trim().to_ascii_uppercase();
        let launch_label = if active_agent.is_empty() {
            "LAUNCH ON SLURM".to_owned()
        } else {
            format!("LAUNCH ({active_agent})")
        };
        items.push(
            iced::widget::button(
                iced::widget::text(launch_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(
                can_launch.then(|| crate::shell::Message::RunSlurmCairnDagForChange {
                    repository: change.repository.clone(),
                    change_id: change.change_id.clone(),
                    dry_run: false,
                }),
            )
            .into(),
        );
        items.push(
            iced::widget::button(
                iced::widget::text("SLURM DAG")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 9])
            .on_press(crate::shell::Message::PrepareSlurmCairnDag {
                repository: change.repository.clone(),
                change_id: change.change_id.clone(),
            })
            .into(),
        );
    } else {
        let tone = match verdict {
            crate::core::CairnDagLaunchability::AllTasksCompleted { .. } => {
                crate::theme::SignalTone::Success
            }
            crate::core::CairnDagLaunchability::DependencyCycle => crate::theme::SignalTone::Danger,
            _ => crate::theme::SignalTone::Warning,
        };
        items.push(crate::views::signal_badge(
            p,
            tone,
            verdict.badge_label().to_owned(),
        ));
    }
    items
}

fn promote_button<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    change: &'a crate::core::CairnChangeSummaryView,
    auth: &crate::core::CallerAuthContext<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let has_checkout =
        crate::core::project_has_checkout(&app.snapshot.projects, &change.repository);
    let is_dispatchable =
        crate::core::project_is_dispatchable(&app.snapshot.projects, &change.repository);
    let is_validation_passed =
        crate::core::cairn_structural_gates_pass(change, &app.snapshot.cairn_changes);
    let promote_action = crate::core::prove_cairn_promote(
        auth,
        &crate::core::CairnPromoteInput {
            repository: &change.repository,
            change_id: &change.change_id,
            project_has_checkout: has_checkout,
            is_dispatchable,
            archived: change.archived,
            validation_passed: is_validation_passed,
            task_done: change.task_done,
            task_total: change.task_total,
            priority: u16::from(crate::core::DEFAULT_CAIRN_PROMOTE_PRIORITY),
            budget_attempts: crate::core::DEFAULT_CAIRN_PROMOTE_BUDGET_ATTEMPTS,
        },
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::CairnPromote {
            witness,
            interactive: true,
            permitted_paths: Vec::new(),
        })
    });
    iced::widget::button(
        iced::widget::text("PROMOTE")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::secondary_button_style(p))
    .padding([5, 9])
    .on_press_maybe(promote_action)
    .into()
}

fn archive_button<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    change: &'a crate::core::CairnChangeSummaryView,
    auth: &crate::core::CallerAuthContext<'_>,
    is_tasks_complete: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let has_checkout =
        crate::core::project_has_checkout(&app.snapshot.projects, &change.repository);
    let archive_action = crate::core::prove_cairn_archive(
        auth,
        &change.repository,
        &change.change_id,
        has_checkout,
        change.archived,
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::CairnArchive {
            witness,
            reason: Some(crate::core::DEFAULT_CAIRN_ARCHIVE_REASON.to_owned()),
        })
    });
    iced::widget::button(
        iced::widget::text("ARCHIVE")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(move |t, s| {
        if is_tasks_complete {
            crate::theme::primary_button_style(p)(t, s)
        } else {
            crate::theme::danger_button_style(p)(t, s)
        }
    })
    .padding([5, 9])
    .on_press_maybe(archive_action)
    .into()
}

pub(super) fn build_buttons<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    change: &'a crate::core::CairnChangeSummaryView,
    auth: &crate::core::CallerAuthContext<'_>,
    is_inspected: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let can_validate = app
        .prove_cairn_validate_target(&change.repository, &change.change_id, Some(change.archived))
        .is_ok();
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(6);
    items.push(
        iced::widget::button(
            iced::widget::text(if is_inspected { "CLOSE" } else { "INSPECT" })
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_inspected))
        .padding([5, 9])
        .on_press(crate::shell::Message::InspectCairnChange(
            change.repository.clone(),
            change.change_id.clone(),
            change.archived,
        ))
        .into(),
    );
    items.push(
        iced::widget::button(
            iced::widget::text("VALIDATE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(can_validate.then(|| {
            crate::shell::Message::ValidateCairnNow(
                change.repository.clone(),
                change.change_id.clone(),
            )
        }))
        .into(),
    );

    if !change.archived {
        let is_tasks_complete = crate::core::cairn_change_tasks_complete(change);
        items.extend(slurm_controls(app, p, change));
        if !is_tasks_complete {
            items.push(promote_button(app, p, change, auth));
        }
        items.push(archive_button(app, p, change, auth, is_tasks_complete));
    }

    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(6.0)
        .into()
}
