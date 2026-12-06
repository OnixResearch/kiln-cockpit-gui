//! Cairn change card header, lifecycle stepper, and summary block.

fn arrow_text<'a>(p: crate::theme::KilnPalette) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::text("->")
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}

fn stepper_tones(
    change: &crate::core::CairnChangeSummaryView,
) -> (
    crate::theme::SignalTone,
    crate::theme::SignalTone,
    crate::theme::SignalTone,
    crate::theme::SignalTone,
) {
    let proposal = if change.has_proposal {
        crate::theme::SignalTone::Success
    } else {
        crate::theme::SignalTone::Queued
    };
    let design = if change.has_design {
        crate::theme::SignalTone::Success
    } else if change.has_proposal {
        crate::theme::SignalTone::Warning
    } else {
        crate::theme::SignalTone::Queued
    };
    let tasks =
        if change.has_tasks && change.task_total > 0 && change.task_done >= change.task_total {
            crate::theme::SignalTone::Success
        } else if change.has_tasks {
            crate::theme::SignalTone::Info
        } else {
            crate::theme::SignalTone::Queued
        };
    let ready = if matches!(
        super::classify::effective_cairn_stage(change),
        super::classify::EffectiveCairnStage::Ready
            | super::classify::EffectiveCairnStage::Completed
    ) {
        crate::theme::SignalTone::Success
    } else {
        crate::theme::SignalTone::Queued
    };
    (proposal, design, tasks, ready)
}

fn stepper_row<'a>(
    p: crate::theme::KilnPalette,
    change: &'a crate::core::CairnChangeSummaryView,
) -> iced::Element<'a, crate::shell::Message> {
    let (proposal_tone, design_tone, tasks_tone, ready_tone) = stepper_tones(change);
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(12);
    items.push(crate::views::signal_badge(
        p,
        proposal_tone,
        "PROPOSAL".to_owned(),
    ));
    items.push(arrow_text(p));
    items.push(crate::views::signal_badge(
        p,
        design_tone,
        "DESIGN".to_owned(),
    ));
    items.push(arrow_text(p));
    items.push(crate::views::signal_badge(
        p,
        tasks_tone,
        format!("TASKS {}/{}", change.task_done, change.task_total),
    ));
    items.push(arrow_text(p));
    items.push(crate::views::signal_badge(
        p,
        ready_tone,
        "READY".to_owned(),
    ));

    if !change.depends_on.is_empty() {
        for dep in change.depends_on.iter().take(4) {
            items.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Queued,
                format!("DEP:{dep}"),
            ));
        }
        if change.depends_on.len() > 4 {
            items.push(
                iced::widget::text(format!("+{}", change.depends_on.len().saturating_sub(4)))
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }
    }
    crate::views::wrap_row(items)
        .spacing(5.0)
        .line_spacing(4.0)
        .into()
}

fn title_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    change: &'a crate::core::CairnChangeSummaryView,
) -> iced::Element<'a, crate::shell::Message> {
    let eff_stage = super::classify::effective_cairn_stage(change);
    let stage_tone = eff_stage.tone();
    let stage_label = eff_stage.badge_label().to_owned();
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(4);
    items.push(crate::views::signal_badge(p, stage_tone, stage_label));
    items.push(
        iced::widget::text(&change.change_id)
            .font(crate::views::FONT_MONO_BOLD)
            .size(13)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
    );
    items.push(
        iced::widget::text(&change.repository)
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    let viewers = crate::core::viewers_for_cairn_change(
        &app.snapshot.presence,
        &change.repository,
        &change.change_id,
        app.snapshot.whoami.as_ref(),
    );
    if let Some(viewing_label) = crate::core::format_viewing_indicator(&viewers) {
        items.push(
            iced::widget::text(viewing_label)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.info)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
    }
    crate::views::wrap_row(items)
        .spacing(8.0)
        .line_spacing(4.0)
        .into()
}

pub(super) fn render_entry<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    change: &'a crate::core::CairnChangeSummaryView,
    auth: &crate::core::CallerAuthContext<'_>,
    is_inspected: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let mut info_col = iced::widget::column![title_row(app, p, change), stepper_row(p, change)]
        .spacing(6)
        .width(iced::Length::Fill);

    if !change.summary.is_empty() {
        let clean_summary = super::classify::sanitize_cairn_summary(&change.summary);
        if !clean_summary.is_empty() {
            info_col = info_col.push(
                iced::widget::text(crate::core::abbreviate_id(&clean_summary, 140))
                    .font(crate::views::FONT_SANS)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );
        }
    }

    let entry_col = iced::widget::column![
        info_col,
        super::actions::build_buttons(app, p, change, auth, is_inspected),
    ]
    .spacing(6)
    .width(iced::Length::Fill);

    iced::widget::container(entry_col)
        .padding([10, 16])
        .width(iced::Length::Fill)
        .into()
}
