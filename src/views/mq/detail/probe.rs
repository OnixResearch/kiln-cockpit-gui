//! Selected PR inspector, CI freshness readout, and touched-path overlap / allowlist breakdown.

pub(crate) struct InspectorCardSpec<'a> {
    pub(crate) selected_row: Option<&'a crate::core::MergeQueueUnifiedRow>,
    pub(crate) path_infos: &'a [crate::core::PathOverlapInfo],
    pub(crate) now_ms: u64,
    pub(crate) green_window_ms: u64,
    pub(crate) max_fifo_skips: u32,
    pub(crate) queue_len: usize,
    pub(crate) can_mutate: bool,
    pub(crate) actor: Option<String>,
}

pub(crate) fn build_inspector_card<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: &InspectorCardSpec<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let mut card = iced::widget::column![
        crate::views::panel_header(p, "PR INSPECTOR & PATH OVERLAP", "TIER-3 EJECT GUARD"),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ];

    let Some(row_item) = spec.selected_row else {
        card = card.push(build_empty_inspector(p));
        return iced::widget::container(card)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into();
    };

    let mut body = build_metadata_block(
        p,
        row_item,
        spec.now_ms,
        spec.green_window_ms,
        spec.max_fifo_skips,
    );
    body = body
        .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
        .push(build_touched_paths_block(p, spec.path_infos))
        .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
        .push(super::controls::build_reorder_and_eject_row(
            app,
            p,
            &super::controls::ActionSpec {
                row_item,
                queue_len: spec.queue_len,
                can_mutate: spec.can_mutate,
                actor: spec.actor.as_deref(),
            },
        ));

    if app.mq_eject_confirm_open {
        body = body.push(super::controls::build_eject_confirm_panel(app, p, row_item));
    }

    card = card.push(
        iced::widget::container(body)
            .padding([10, 14])
            .width(iced::Length::Fill),
    );
    iced::widget::container(card)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

fn build_empty_inspector<'a>(
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text(
            "Select any PR in the train or queue to inspect touched paths, CI freshness, and controls.",
        )
        .font(crate::views::FONT_MONO)
        .size(11)
        .color(p.muted_foreground),
    )
    .padding([12, 14])
    .into()
}

fn build_pr_badge_row<'a>(
    p: crate::theme::KilnPalette,
    row_item: &crate::core::MergeQueueUnifiedRow,
) -> iced::Element<'a, crate::shell::Message> {
    let entry = &row_item.entry;
    let (review_tone, review_label) = if entry.reviewed {
        (crate::theme::SignalTone::Success, "REVIEWED")
    } else {
        (crate::theme::SignalTone::Danger, "UNREVIEWED")
    };
    crate::views::wrap_row(vec![
        iced::widget::text(format!("PR #{}", entry.pr_number))
            .font(crate::views::FONT_MONO_BOLD)
            .size(13)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
        crate::views::signal_badge(
            p,
            row_item.kind.tone(),
            row_item.kind.badge_label().to_owned(),
        ),
        crate::views::signal_badge(p, review_tone, review_label.to_owned()),
    ])
    .spacing(6.0)
    .line_spacing(4.0)
    .into()
}

fn build_freshness_line<'a>(
    p: crate::theme::KilnPalette,
    entry: &crate::core::MergeTrainEntryView,
    now_ms: u64,
    green_window_ms: u64,
    max_fifo_skips: u32,
) -> iced::Element<'a, crate::shell::Message> {
    let freshness =
        crate::core::compute_green_freshness(entry.last_green_ms, now_ms, green_window_ms);
    let freshness_status = if freshness.expired {
        "EXPIRED".to_owned()
    } else {
        format!(
            "{} left",
            crate::core::format_compact_duration_ms(freshness.remaining_ms)
        )
    };
    let freshness_color = match freshness.tone {
        crate::theme::SignalTone::Danger => p.danger,
        crate::theme::SignalTone::Warning => p.warning,
        _ => p.foreground,
    };
    iced::widget::text(format!(
        "Green CI: {} / {} ({freshness_status}) · Skips: {}/{max_fifo_skips}",
        crate::core::format_compact_duration_ms(freshness.age_ms),
        crate::core::format_compact_duration_ms(freshness.window_ms),
        entry.fifo_skips,
    ))
    .font(crate::views::FONT_MONO)
    .size(10)
    .color(freshness_color)
    .into()
}

fn build_metadata_block<'a>(
    p: crate::theme::KilnPalette,
    row_item: &crate::core::MergeQueueUnifiedRow,
    now_ms: u64,
    green_window_ms: u64,
    max_fifo_skips: u32,
) -> iced::widget::Column<'a, crate::shell::Message> {
    let entry = &row_item.entry;
    let short_sha = if entry.head_sha.is_empty() {
        "n/a".to_owned()
    } else {
        crate::core::abbreviate_id(&entry.head_sha, 10)
    };
    let enqueued_age = if entry.enqueued_at_ms > 0 {
        format!(
            "{} ago",
            crate::core::format_compact_duration_ms(now_ms.saturating_sub(entry.enqueued_at_ms))
        )
    } else {
        "n/a".to_owned()
    };
    let pos_meta = match row_item.position {
        Some(pos) => format!("pos #{pos}"),
        None => row_item.kind.badge_label().to_owned(),
    };
    let change_label = entry
        .change_id
        .as_deref()
        .map_or_else(|| "none".to_owned(), |c| crate::core::abbreviate_id(c, 14));

    iced::widget::column![
        build_pr_badge_row(p, row_item),
        iced::widget::text(format!("{pos_meta} · @{} · {short_sha}", entry.author))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        iced::widget::text(format!(
            "Change: {change_label}  ·  Enqueued: {enqueued_age}"
        ))
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground),
        build_freshness_line(p, entry, now_ms, green_window_ms, max_fifo_skips),
    ]
    .spacing(5)
}

fn build_touched_paths_block<'a>(
    p: crate::theme::KilnPalette,
    path_infos: &[crate::core::PathOverlapInfo],
) -> iced::Element<'a, crate::shell::Message> {
    let mut col = iced::widget::column![
        iced::widget::text(format!("TOUCHED PATHS ({})", path_infos.len()))
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground),
    ]
    .spacing(5);

    if path_infos.is_empty() {
        col = col.push(
            iced::widget::text(
                "No touched_paths recorded (treated as opaque under conflict-aware grouping).",
            )
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
        );
        return col.into();
    }

    for info in path_infos.iter().take(12) {
        let (prefix, suffix, color) = if let Some(regen_id) = &info.autofix_regenerator {
            ("~", format!(" [AUTOFIX: {regen_id}]"), p.info)
        } else if !info.overlapping_prs.is_empty() {
            let list = info
                .overlapping_prs
                .iter()
                .map(|n| format!("#{n}"))
                .collect::<Vec<_>>()
                .join(",");
            ("!", format!(" OVERLAPS {list}"), p.danger)
        } else {
            (".", String::new(), p.foreground)
        };
        col = col.push(
            iced::widget::text(format!("{prefix} {}{suffix}", info.path))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(color)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }

    if path_infos.len() > 12 {
        col = col.push(
            iced::widget::text(format!("… +{} more paths", path_infos.len() - 12))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
        );
    }
    col.into()
}
