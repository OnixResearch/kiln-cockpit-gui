//! Cairn change card header, lifecycle stepper, task progress bar, and summary block.

const TASK_BAR_WIDTH: f32 = 128.0;
const TASK_BAR_HEIGHT: f32 = 8.0;

/// Compute `(percent_f32, percent_u8, label)` for a Cairn change's task progress bar.
fn task_progress_metrics(task_done: u32, task_total: u32) -> (f32, u8, String) {
    if task_total == 0 {
        return (0.0, 0, "0% (0/0)".to_owned());
    }
    let clamped_done = task_done.min(task_total);
    let pct_u64 = (u64::from(clamped_done) * 100) / u64::from(task_total);
    let pct_u8 = u8::try_from(pct_u64.min(100)).unwrap_or(100);
    (
        f32::from(pct_u8),
        pct_u8,
        format!("{pct_u8}% ({task_done}/{task_total})"),
    )
}

fn task_progress_bar_style(
    p: crate::theme::KilnPalette,
    pct_u8: u8,
) -> impl Fn(&iced::Theme) -> iced::widget::progress_bar::Style {
    let fill = if pct_u8 >= 100 {
        p.success
    } else if pct_u8 > 0 {
        p.info
    } else {
        p.muted_foreground
    };
    move |_theme| iced::widget::progress_bar::Style {
        background: iced::Background::Color(p.muted),
        bar: iced::Background::Color(fill),
        border: crate::theme::square_border(p.border_emphasis, 1.0),
    }
}

fn task_progress_row<'a>(
    p: crate::theme::KilnPalette,
    change: &crate::core::CairnChangeSummaryView,
) -> iced::Element<'a, crate::shell::Message> {
    let (pct_f32, pct_u8, label) = task_progress_metrics(change.task_done, change.task_total);
    let label_color = if pct_u8 >= 100 && change.task_total > 0 {
        p.success
    } else if pct_u8 > 0 {
        p.foreground
    } else {
        p.muted_foreground
    };
    iced::widget::row![
        iced::widget::progress_bar(0.0..=100.0, pct_f32)
            .style(task_progress_bar_style(p, pct_u8))
            .width(iced::Length::Fixed(TASK_BAR_WIDTH))
            .height(iced::Length::Fixed(TASK_BAR_HEIGHT)),
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(label_color)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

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
    let mut info_col = iced::widget::column![
        title_row(app, p, change),
        stepper_row(p, change),
        task_progress_row(p, change),
    ]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_progress_metrics_computes_clamped_percent_and_label() {
        assert_eq!(task_progress_metrics(0, 0), (0.0, 0, "0% (0/0)".to_owned()));
        assert_eq!(task_progress_metrics(4, 8), (50.0, 50, "50% (4/8)".to_owned()));
        assert_eq!(
            task_progress_metrics(8, 8),
            (100.0, 100, "100% (8/8)".to_owned())
        );
        assert_eq!(
            task_progress_metrics(10, 8),
            (100.0, 100, "100% (10/8)".to_owned())
        );
    }
}
