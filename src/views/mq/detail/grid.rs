//! Unified in-flight and queued PR table with filter chips and bucket counters.

pub(crate) struct QueueTableSpec<'a> {
    pub(crate) mt: &'a crate::core::MergeTrainStatusView,
    pub(crate) all_rows: &'a [crate::core::MergeQueueUnifiedRow],
    pub(crate) selected_pr: Option<u64>,
    pub(crate) overlapping_with_selected: &'a std::collections::BTreeSet<u64>,
    pub(crate) now_ms: u64,
    pub(crate) green_window_ms: u64,
    pub(crate) max_fifo_skips: u32,
    pub(crate) can_mutate: bool,
    pub(crate) actor: Option<String>,
}

struct RowBucketCounts {
    all: usize,
    in_flight: usize,
    queued: usize,
    skipped: usize,
    green_warn: usize,
}

pub(crate) fn build_unified_table<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: &QueueTableSpec<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let filtered = super::super::logic::filter_merge_queue_rows(
        spec.all_rows,
        app.mq_filter,
        &app.filter,
        spec.now_ms,
        spec.green_window_ms,
    );
    let counts = count_row_buckets(spec.all_rows, spec.now_ms, spec.green_window_ms);

    let mut panel = iced::widget::column![
        crate::views::panel_header(
            p,
            "QUEUE & IN-FLIGHT ENTRIES",
            format!("{} SHOWN / {} TOTAL", filtered.len(), spec.all_rows.len()),
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        build_filter_bar(app.mq_filter, p, &counts),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        build_table_header(p),
    ];

    let auth = app.caller_auth_context();
    let actor_str = spec.actor.as_deref().unwrap_or("");
    let row_ctx = super::entry::TableRowCtx {
        auth: &auth,
        actor_str,
        selected_pr: spec.selected_pr,
        overlapping_with_selected: spec.overlapping_with_selected,
        now_ms: spec.now_ms,
        green_window_ms: spec.green_window_ms,
        max_fifo_skips: spec.max_fifo_skips,
        queue_len: spec.mt.queue.len(),
        can_mutate: spec.can_mutate,
    };

    for row_item in &filtered {
        panel = panel
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
        panel = panel.push(super::entry::build_table_row(p, row_item, &row_ctx));
        if row_item.is_barrier {
            panel = panel.push(super::entry::build_barrier_note(
                p,
                row_item.entry.fifo_skips,
                spec.max_fifo_skips,
            ));
        }
    }

    if filtered.is_empty() {
        panel = panel
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(build_empty_table_notice(p, spec.all_rows.is_empty()));
    }

    iced::widget::container(panel)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}

fn count_row_buckets(
    all_rows: &[crate::core::MergeQueueUnifiedRow],
    now_ms: u64,
    green_window_ms: u64,
) -> RowBucketCounts {
    let in_flight = all_rows.iter().filter(|r| r.kind.is_in_flight()).count();
    let queued = all_rows.iter().filter(|r| !r.kind.is_in_flight()).count();
    let skipped = all_rows
        .iter()
        .filter(|r| {
            matches!(
                r.kind,
                crate::core::MergeQueueRowKind::Skipped | crate::core::MergeQueueRowKind::Barrier
            ) || r.entry.fifo_skips > 0
        })
        .count();
    let green_warn = all_rows
        .iter()
        .filter(|r| {
            let f = crate::core::compute_green_freshness(
                r.entry.last_green_ms,
                now_ms,
                green_window_ms,
            );
            f.expired || f.remaining_ms < crate::core::MERGE_TRAIN_GREEN_WARN_MS
        })
        .count();
    RowBucketCounts {
        all: all_rows.len(),
        in_flight,
        queued,
        skipped,
        green_warn,
    }
}

fn build_filter_bar<'a>(
    active_filter: crate::core::MergeQueueFilter,
    p: crate::theme::KilnPalette,
    counts: &RowBucketCounts,
) -> iced::Element<'a, crate::shell::Message> {
    let filter_chip = |label: String, chip: crate::core::MergeQueueFilter| {
        let is_active = active_filter == chip;
        iced::widget::button(
            iced::widget::text(label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_active))
        .padding([4, 9])
        .on_press(crate::shell::Message::SetMergeQueueFilter(chip))
    };

    iced::widget::container(
        crate::views::wrap_row(vec![
            filter_chip(
                format!("ALL ({})", counts.all),
                crate::core::MergeQueueFilter::All,
            )
            .into(),
            filter_chip(
                format!("IN-FLIGHT ({})", counts.in_flight),
                crate::core::MergeQueueFilter::InFlight,
            )
            .into(),
            filter_chip(
                format!("QUEUED ({})", counts.queued),
                crate::core::MergeQueueFilter::Queued,
            )
            .into(),
            filter_chip(
                format!("SKIPPED ({})", counts.skipped),
                crate::core::MergeQueueFilter::Skipped,
            )
            .into(),
            filter_chip(
                format!("GREEN<2H ({})", counts.green_warn),
                crate::core::MergeQueueFilter::GreenUnder2h,
            )
            .into(),
        ])
        .spacing(6.0)
        .line_spacing(6.0),
    )
    .padding([8, 14])
    .width(iced::Length::Fill)
    .into()
}

fn build_table_header<'a>(
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::row![
            iced::widget::text("STATE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fixed(56.0)),
            iced::widget::text("POS")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fixed(34.0)),
            iced::widget::text("PR / AUTHOR")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::FillPortion(3)),
            iced::widget::text("SKIPS")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fixed(38.0)),
            iced::widget::text("8H GREEN")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::FillPortion(3)),
            iced::widget::text("ACTIONS")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .width(iced::Length::Fixed(128.0)),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
    )
    .padding([6, 10])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

fn build_empty_table_notice<'a>(
    p: crate::theme::KilnPalette,
    is_queue_empty: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let empty_msg = if is_queue_empty {
        "Merge queue is empty (no active batch, bisect, or queued PRs)."
    } else {
        "No PRs match the active filter."
    };
    iced::widget::container(
        iced::widget::text(empty_msg)
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground),
    )
    .padding([12, 16])
    .width(iced::Length::Fill)
    .into()
}
