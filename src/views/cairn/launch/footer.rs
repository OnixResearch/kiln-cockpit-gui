//! CPU input, readiness verdict badge, and dispatch buttons for the Slurm DAG panel.

fn verdict_badge<'a>(
    p: crate::theme::KilnPalette,
    verdict: crate::core::CairnDagLaunchability,
) -> iced::Element<'a, crate::shell::Message> {
    match verdict {
        crate::core::CairnDagLaunchability::Launchable {
            launchable_nodes, ..
        } => crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            format!("{launchable_nodes} LAUNCHABLE"),
        ),
        crate::core::CairnDagLaunchability::DependencyCycle => crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Danger,
            verdict.badge_label().to_owned(),
        ),
        _ => crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Warning,
            format!("0 LAUNCHABLE ({})", verdict.badge_label()),
        ),
    }
}

fn status_badge<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    selected_repo: &str,
    selected_root: Option<&str>,
) -> Option<iced::Element<'a, crate::shell::Message>> {
    let is_slurm_unavailable = app.snapshot.slurm_status.is_none();
    let is_slurm_disabled = app
        .snapshot
        .slurm_status
        .as_ref()
        .is_some_and(|s| !s.enabled || !s.configured);
    let is_slurm_at_capacity = app
        .snapshot
        .slurm_status
        .as_ref()
        .is_some_and(|s| s.max_in_flight > 0 && s.active_jobs >= s.max_in_flight);
    let has_loaded_changes = !app.snapshot.cairn_changes.is_empty();

    if is_slurm_unavailable {
        return Some(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Warning,
            "SLURM UNAVAILABLE".to_owned(),
        ));
    }
    if is_slurm_disabled {
        return Some(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Warning,
            "SLURM DISABLED".to_owned(),
        ));
    }
    if is_slurm_at_capacity {
        return Some(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Warning,
            "SLURM AT CAPACITY".to_owned(),
        ));
    }
    if has_loaded_changes && !selected_repo.is_empty() {
        let verdict = crate::core::evaluate_cairn_dag_launchability(
            &app.snapshot.cairn_changes,
            selected_repo,
            selected_root,
        );
        return Some(verdict_badge(p, verdict));
    }
    None
}

fn dispatch_buttons<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    selected_repo: &str,
    selected_root: Option<&str>,
) -> [iced::Element<'a, crate::shell::Message>; 2] {
    let can_dry_run = !app.slurm_cairn_dag_inflight
        && app
            .prove_slurm_cairn_dag_plan_for(selected_repo, selected_root)
            .is_ok();
    let can_live_run = !app.slurm_cairn_dag_inflight
        && app
            .prove_slurm_cairn_dag_launch_for(selected_repo, selected_root)
            .is_ok();
    let preview_label = if app.slurm_cairn_dag_inflight {
        "PREVIEWING…"
    } else {
        "PREVIEW DAG (DRY RUN)"
    };
    [
        iced::widget::button(
            iced::widget::text(preview_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 11])
        .on_press_maybe(
            can_dry_run.then_some(crate::shell::Message::RunSlurmCairnDag { dry_run: true }),
        )
        .into(),
        iced::widget::button(
            iced::widget::text("LAUNCH ON SLURM")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 12])
        .on_press_maybe(
            can_live_run.then_some(crate::shell::Message::RunSlurmCairnDag { dry_run: false }),
        )
        .into(),
    ]
}

pub(super) fn render_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.slurm_cairn_dag_form;
    let selected_repo = form.repository.trim();
    let selected_root = form
        .root_change_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut items: Vec<iced::Element<'_, crate::shell::Message>> = Vec::with_capacity(5);
    items.push(
        iced::widget::text("CPUS:")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    items.push(
        iced::widget::text_input("4", &form.cpus)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::SlurmCairnDagCpusChanged)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::Fixed(56.0))
            .into(),
    );
    if let Some(badge) = status_badge(app, p, selected_repo, selected_root) {
        items.push(badge);
    }
    items.extend(dispatch_buttons(app, p, selected_repo, selected_root));
    crate::views::wrap_row(items)
        .spacing(8.0)
        .line_spacing(6.0)
        .into()
}
