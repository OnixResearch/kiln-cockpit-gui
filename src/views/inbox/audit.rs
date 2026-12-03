//! MUTATION AUDIT combat log: filterable, newest-first session mutations with fence,
//! resource-version transition, and outcome, plus the in-flight indicator.

const SECS_PER_DAY: u64 = 86_400;

/// UTC time of day `HH:MM:SS UTC` from epoch milliseconds (integer math only).
fn clock_label(at_ms: u64) -> String {
    let secs = (at_ms / 1000) % SECS_PER_DAY;
    format!(
        "{:02}:{:02}:{:02} UTC",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

fn outcome_mark(
    p: crate::theme::KilnPalette,
    outcome: crate::core::upgrade::AuditOutcome,
) -> (&'static str, iced::Color) {
    match outcome {
        crate::core::upgrade::AuditOutcome::Succeeded => ("OK", p.success),
        crate::core::upgrade::AuditOutcome::Conflict => ("CONFLICT", p.warning),
        crate::core::upgrade::AuditOutcome::Failed => ("ERR", p.danger),
    }
}

fn or_dash(raw: &str) -> &str {
    if raw.trim().is_empty() { "—" } else { raw }
}

/// `HH:MM:SS UTC · ACTOR · ACTION · TARGET · F<fence>|— · RV a->b|a->?`.
fn summary_line(entry: &crate::core::upgrade::AuditEntry) -> String {
    let fence = entry.fence.map_or_else(|| "—".to_owned(), |f| format!("F{f}"));
    let after = entry
        .rv_after
        .map_or_else(|| "?".to_owned(), |rv| rv.to_string());
    format!(
        "{} · {} · {} · {} · {fence} · RV {}->{after}",
        clock_label(entry.at_ms),
        or_dash(&entry.actor).to_uppercase(),
        or_dash(&entry.action).to_uppercase(),
        or_dash(&entry.target),
        entry.rv_before,
    )
}

fn entry_row<'a>(
    p: crate::theme::KilnPalette,
    entry: &crate::core::upgrade::AuditEntry,
) -> iced::Element<'a, crate::shell::Message> {
    let (label, color) = outcome_mark(p, entry.outcome);
    let mut col = iced::widget::column![
        iced::widget::row![
            iced::widget::text(summary_line(entry))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
            super::mono_label(label.to_owned(), 11).color(color),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Start),
    ]
    .spacing(2)
    .width(iced::Length::Fill);
    if !entry.detail.trim().is_empty() {
        col = col.push(
            iced::widget::text(entry.detail.clone())
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }
    iced::widget::container(col)
        .padding([6, 12])
        .width(iced::Length::Fill)
        .into()
}

fn in_flight_row<'a>(
    p: crate::theme::KilnPalette,
    label: String,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(p.info)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .padding([6, 12])
    .width(iced::Length::Fill)
    .style(crate::theme::notice_banner_style(p))
    .into()
}

fn controls<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text_input(
            "Filter audit (actor, action, target, outcome)…",
            &app.hud.audit_filter,
        )
        .font(crate::views::FONT_MONO)
        .size(11)
        .padding([5, 8])
        .width(iced::Length::Fill)
        .style(crate::theme::input_style(p))
        .on_input(|query| super::ui(crate::shell::UiMsg::AuditFilterChanged(query))),
        iced::widget::button(super::mono_label("COPY AUDIT LOG".to_owned(), 10))
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(super::ui(crate::shell::UiMsg::CopyAuditExport)),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

fn empty_note<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(p.muted_foreground),
    )
    .padding(16)
    .width(iced::Length::Fill)
    .into()
}

/// MUTATION AUDIT panel: filter, export, in-flight row, and newest-first entries.
pub(super) fn timeline(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let entries = app.hud.audit.filtered(&app.hud.audit_filter);
    let mut col = iced::widget::column![
        crate::views::panel_header(p, "MUTATION AUDIT", format!("{} SHOWN", entries.len())),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(controls(app, p))
            .padding([8, 12])
            .width(iced::Length::Fill),
    ]
    .width(iced::Length::Fill);
    if let Some(meta) = &app.hud.pending_audit_meta {
        col = col.push(in_flight_row(
            p,
            format!("IN FLIGHT · {} {}", meta.action, meta.target),
        ));
    }
    if entries.is_empty() {
        let label = if app.hud.audit.filtered("").is_empty() {
            "NO MUTATIONS RECORDED THIS SESSION"
        } else {
            "NO AUDIT ENTRIES MATCH THE FILTER"
        };
        col = col.push(empty_note(p, label));
    }
    for entry in entries {
        col = col
            .push(entry_row(p, entry))
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
    }
    iced::widget::container(col)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
