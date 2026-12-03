//! Individual unified queue table row, inline reorder controls, and barrier annotation.

pub(super) struct TableRowCtx<'a> {
    pub(super) auth: &'a crate::core::CallerAuthContext<'a>,
    pub(super) actor_str: &'a str,
    pub(super) selected_pr: Option<u64>,
    pub(super) overlapping_with_selected: &'a std::collections::BTreeSet<u64>,
    pub(super) now_ms: u64,
    pub(super) green_window_ms: u64,
    pub(super) max_fifo_skips: u32,
    pub(super) queue_len: usize,
    pub(super) can_mutate: bool,
}

pub(super) fn build_table_row<'a>(
    p: crate::theme::KilnPalette,
    row_item: &crate::core::MergeQueueUnifiedRow,
    ctx: &TableRowCtx<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let select_area = build_row_select_button(p, row_item, ctx);
    let actions = build_row_actions(p, row_item, ctx);
    let full_row = iced::widget::row![
        select_area,
        iced::widget::container(actions).width(iced::Length::Fixed(128.0)),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill);

    iced::widget::container(full_row)
        .padding([2, 6])
        .width(iced::Length::Fill)
        .into()
}

struct RowMetricsText {
    pos_label: String,
    skips_label: String,
    skips_color: iced::Color,
    freshness_bar_pct: f32,
    freshness_text: String,
    freshness_color: iced::Color,
}

fn compute_row_metrics(
    p: crate::theme::KilnPalette,
    row_item: &crate::core::MergeQueueUnifiedRow,
    ctx: &TableRowCtx<'_>,
) -> RowMetricsText {
    let freshness = crate::core::compute_green_freshness(
        row_item.entry.last_green_ms,
        ctx.now_ms,
        ctx.green_window_ms,
    );
    let pos_label = match row_item.position {
        Some(pos) => format!("#{pos}"),
        None if row_item.kind == crate::core::MergeQueueRowKind::Deferred => "DEF".to_owned(),
        None => "RUN".to_owned(),
    };
    let skips_color = if row_item.is_barrier || row_item.entry.fifo_skips >= ctx.max_fifo_skips {
        p.danger
    } else if row_item.entry.fifo_skips > 0 {
        p.warning
    } else {
        p.muted_foreground
    };
    let freshness_text = if freshness.expired {
        "STALE".to_owned()
    } else {
        format!(
            "{} left",
            crate::core::format_compact_duration_ms(freshness.remaining_ms)
        )
    };
    let freshness_color = match freshness.tone {
        crate::theme::SignalTone::Danger => p.danger,
        crate::theme::SignalTone::Warning => p.warning,
        _ => p.muted_foreground,
    };
    RowMetricsText {
        pos_label,
        skips_label: format!("{}/{}", row_item.entry.fifo_skips, ctx.max_fifo_skips),
        skips_color,
        freshness_bar_pct: freshness.bar_pct,
        freshness_text,
        freshness_color,
    }
}

fn build_row_select_button<'a>(
    p: crate::theme::KilnPalette,
    row_item: &crate::core::MergeQueueUnifiedRow,
    ctx: &TableRowCtx<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let pr = row_item.entry.pr_number;
    let is_selected = ctx.selected_pr == Some(pr);
    let is_overlapping = ctx.overlapping_with_selected.contains(&pr);
    let metrics = compute_row_metrics(p, row_item, ctx);
    let author_line = if is_overlapping {
        format!("@{} · OVERLAP", row_item.entry.author)
    } else {
        format!("@{}", row_item.entry.author)
    };

    iced::widget::button(
        iced::widget::row![
            iced::widget::container(crate::views::signal_badge(
                p,
                row_item.kind.tone(),
                row_item.kind.badge_label().to_owned(),
            ))
            .width(iced::Length::Fixed(56.0)),
            iced::widget::text(metrics.pos_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(if row_item.kind.is_in_flight() {
                    p.info
                } else {
                    p.muted_foreground
                })
                .width(iced::Length::Fixed(34.0)),
            build_pr_author_cell(p, pr, author_line, is_overlapping),
            iced::widget::text(metrics.skips_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(metrics.skips_color)
                .width(iced::Length::Fixed(38.0)),
            build_freshness_cell(
                p,
                metrics.freshness_bar_pct,
                metrics.freshness_text,
                metrics.freshness_color,
            ),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill),
    )
    .style(crate::theme::row_select_button_style(p, is_selected))
    .padding([6, 6])
    .width(iced::Length::Fill)
    .on_press(crate::shell::Message::SelectMergeQueuePr(Some(pr)))
    .into()
}

fn build_pr_author_cell<'a>(
    p: crate::theme::KilnPalette,
    pr: u64,
    author_line: String,
    is_overlapping: bool,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![
        iced::widget::text(format!("PR #{pr}"))
            .font(crate::views::FONT_MONO_BOLD)
            .size(12)
            .color(p.foreground),
        iced::widget::text(author_line)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(if is_overlapping {
                p.danger
            } else {
                p.muted_foreground
            })
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(1)
    .width(iced::Length::FillPortion(3))
    .into()
}

fn build_freshness_cell<'a>(
    p: crate::theme::KilnPalette,
    bar_pct: f32,
    freshness_text: String,
    freshness_color: iced::Color,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![
        iced::widget::progress_bar(0.0..=100.0, bar_pct)
            .style(crate::theme::meter_bar_style(p, bar_pct))
            .height(iced::Length::Fixed(8.0)),
        iced::widget::text(freshness_text)
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(freshness_color),
    ]
    .spacing(3)
    .width(iced::Length::FillPortion(3))
    .into()
}

fn build_reorder_button<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
    action: Option<crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::button(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::secondary_button_style(p))
    .padding([4, 5])
    .on_press_maybe(action)
    .into()
}

fn prove_reorder_msg(
    ctx: &TableRowCtx<'_>,
    pr: u64,
    pos: usize,
    target_pos: usize,
) -> Option<crate::shell::Message> {
    let current_position = u64::try_from(pos).ok()?;
    let new_position = u64::try_from(target_pos).ok()?;
    let queue_len = u64::try_from(ctx.queue_len).ok()?;
    crate::core::prove_merge_train_reorder(
        ctx.auth,
        &kiln_fleet_core::action_witnesses::MergeTrainReorderInput {
            actor: ctx.actor_str,
            pr_number: pr,
            current_position: Some(current_position),
            new_position,
            queue_len,
        },
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::MergeTrainReorder {
            witness,
        })
    })
}

fn build_row_actions<'a>(
    p: crate::theme::KilnPalette,
    row_item: &crate::core::MergeQueueUnifiedRow,
    ctx: &TableRowCtx<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let pr = row_item.entry.pr_number;
    let mut actions = iced::widget::row![iced::widget::horizontal_space()]
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

    if let Some(pos) = row_item.position {
        let up_action = prove_reorder_msg(ctx, pr, pos, pos.saturating_sub(1));
        let down_action = prove_reorder_msg(ctx, pr, pos, pos.saturating_add(1));
        let top_action = prove_reorder_msg(ctx, pr, pos, 1);
        actions = actions
            .push(build_reorder_button(p, "UP", up_action))
            .push(build_reorder_button(p, "DN", down_action))
            .push(build_reorder_button(p, "TOP", top_action));
    }

    actions
        .push(
            iced::widget::button(
                iced::widget::text("EJ")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([4, 6])
            .on_press_maybe(
                ctx.can_mutate
                    .then_some(crate::shell::Message::OpenMergeQueueEjectConfirm(pr)),
            ),
        )
        .into()
}

pub(super) fn build_barrier_note<'a>(
    p: crate::theme::KilnPalette,
    fifo_skips: u32,
    max_fifo_skips: u32,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text(format!(
            "  ^ anti-starvation barrier ({fifo_skips}/{max_fifo_skips} skips): blocks later conflict-aware jumps",
        ))
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.danger),
    )
    .padding([2, 14])
    .width(iced::Length::Fill)
    .into()
}
