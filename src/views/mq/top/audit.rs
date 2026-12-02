//! Bounded live merge-train events and hooks log card (newest first).

pub(crate) fn build_events_panel<'a>(
    p: crate::theme::KilnPalette,
    events: &'a [crate::core::MergeTrainEventView],
) -> iced::Element<'a, crate::shell::Message> {
    let ordered = super::super::logic::order_recent_events_newest_first(events);
    let mut panel = iced::widget::column![
        crate::views::panel_header(
            p,
            "LIVE EVENTS & HOOKS",
            format!("{} EVENTS (NEWEST FIRST)", ordered.len()),
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ];

    if ordered.is_empty() {
        panel = panel.push(
            iced::widget::container(
                iced::widget::text("No lifecycle events recorded yet.")
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            )
            .padding([10, 14]),
        );
    } else {
        for ev in ordered.into_iter().take(24) {
            panel = panel
                .push(build_event_item(p, ev))
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
        }
    }

    iced::widget::container(panel)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

fn format_event_summary(ev: &crate::core::MergeTrainEventView) -> String {
    let mut parts = Vec::with_capacity(4);
    if let Some(bid) = &ev.batch_id {
        parts.push(crate::core::abbreviate_id(bid, 10));
    }
    if !ev.pr_numbers.is_empty() {
        let prs = ev
            .pr_numbers
            .iter()
            .map(|n| format!("#{n}"))
            .collect::<Vec<_>>()
            .join(",");
        parts.push(format!("[{prs}]"));
    }
    if let Some(sha) = &ev.landed_sha {
        parts.push(format!("->{}", crate::core::abbreviate_id(sha, 7)));
    }
    if let Some(actor) = &ev.actor {
        parts.push(format!("by {actor}"));
    }
    parts.join(" ")
}

fn build_event_item<'a>(
    p: crate::theme::KilnPalette,
    ev: &'a crate::core::MergeTrainEventView,
) -> iced::Element<'a, crate::shell::Message> {
    let (badge_label, tone) = super::super::logic::classify_merge_train_event_badge(&ev.kind);
    let ts = crate::core::format_utc_hms_ms(ev.timestamp_ms);
    let summary = format_event_summary(ev);

    let mut ev_col = iced::widget::column![
        iced::widget::row![
            iced::widget::text(ts)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            crate::views::signal_badge(p, tone, badge_label.to_owned()),
            iced::widget::text(summary)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill),
    ]
    .spacing(2);

    if let Some(details) = &ev.details {
        ev_col = ev_col.push(
            iced::widget::text(details.as_str())
                .font(crate::views::FONT_SANS)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }
    if !ev.conflicts.is_empty() {
        let conflict_list = ev
            .conflicts
            .iter()
            .take(3)
            .map(|c| match c.line {
                Some(l) => format!("{}:{l}", c.path),
                None => c.path.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ");
        ev_col = ev_col.push(
            iced::widget::text(format!("conflicts: {conflict_list}"))
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.danger),
        );
    }

    iced::widget::container(ev_col)
        .padding([6, 12])
        .width(iced::Length::Fill)
        .into()
}
