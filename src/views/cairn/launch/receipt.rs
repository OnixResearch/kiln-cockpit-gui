//! Slurm wave summary and per-node execution status display.

fn summary_row<'a>(
    p: crate::theme::KilnPalette,
    wave: &'a kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
) -> iced::Element<'a, crate::shell::Message> {
    let mode_tone = if wave.dry_run {
        crate::theme::SignalTone::Info
    } else {
        crate::theme::SignalTone::Success
    };
    let mode_label = if wave.dry_run { "DRY RUN" } else { "LAUNCHED" };
    let submitted_label = if wave.dry_run {
        format!(
            "PLANNED {}",
            crate::core::slurm_cairn_dag_planned_count(wave)
        )
    } else {
        format!("SUBMITTED {}", wave.submitted_count)
    };
    let skipped_tone = if wave.skipped_count > 0 {
        crate::theme::SignalTone::Warning
    } else {
        crate::theme::SignalTone::Queued
    };
    let items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        crate::views::signal_badge(p, mode_tone, mode_label.to_owned()),
        iced::widget::text(format!("WAVE {}", wave.wave_id))
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
        crate::views::signal_badge(p, crate::theme::SignalTone::Success, submitted_label),
        crate::views::signal_badge(p, skipped_tone, format!("SKIPPED {}", wave.skipped_count)),
        iced::widget::text(format!(
            "{} · {} · {}",
            wave.repository, wave.agent_kind, wave.partition
        ))
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::None)
        .into(),
    ];
    crate::views::wrap_row(items)
        .spacing(8.0)
        .line_spacing(4.0)
        .into()
}

fn node_status_badge<'a>(
    p: crate::theme::KilnPalette,
    node: &'a kiln_fleet_core::wire_types::SlurmCairnDagNodeDto,
    is_dry_run: bool,
) -> iced::Element<'a, crate::shell::Message> {
    if let Some(job_id) = node.slurm_job_id.as_deref().filter(|s| !s.is_empty()) {
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Success,
            format!("JOB {job_id}"),
        )
    } else if let Some(reason) = node.skipped_reason.as_deref().filter(|s| !s.is_empty()) {
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Warning,
            format!("SKIPPED: {reason}"),
        )
    } else if is_dry_run {
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            "DRY-RUN READY".to_owned(),
        )
    } else {
        crate::views::signal_badge(p, crate::theme::SignalTone::Queued, "PENDING".to_owned())
    }
}

fn node_row<'a>(
    p: crate::theme::KilnPalette,
    idx: usize,
    node: &'a kiln_fleet_core::wire_types::SlurmCairnDagNodeDto,
    is_dry_run: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(6);
    items.push(
        iced::widget::text(format!("{:02}", idx + 1))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    items.push(crate::views::signal_badge(
        p,
        crate::core::classify_cairn_stage_tone(&node.stage, false),
        node.stage.to_uppercase(),
    ));
    items.push(
        iced::widget::text(&node.change_id)
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
    );
    items.push(
        iced::widget::text("->")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    items.push(node_status_badge(p, node, is_dry_run));

    if let Some(dep_expr) = node
        .dependency_expr
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        items.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            dep_expr.to_owned(),
        ));
    } else if !node.depends_on.is_empty() {
        items.push(
            iced::widget::text(format!("deps: {}", node.depends_on.join(", ")))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .into(),
        );
    }

    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

pub(in crate::views::cairn) fn render_wave<'a>(
    p: crate::theme::KilnPalette,
    wave: &'a kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
) -> iced::Element<'a, crate::shell::Message> {
    let mut wave_col = iced::widget::column![summary_row(p, wave)].spacing(6);
    if wave.nodes.is_empty() {
        wave_col = wave_col.push(
            iced::widget::text("No eligible Cairn nodes in wave.")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
        );
    } else {
        for (idx, node) in wave.nodes.iter().enumerate() {
            wave_col = wave_col.push(node_row(p, idx, node, wave.dry_run));
        }
    }
    wave_col.into()
}
