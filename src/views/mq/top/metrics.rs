//! Six-KPI merge-train telemetry strip covering all 12 operational counters.

pub(crate) fn build_kpi_strip<'a>(
    p: crate::theme::KilnPalette,
    mt: &'a crate::core::MergeTrainStatusView,
) -> iced::Element<'a, crate::shell::Message> {
    let row_first = build_kpi_first_row(p, mt);
    let row_second = build_kpi_second_row(p, &mt.metrics);
    iced::widget::container(iced::widget::column![
        row_first,
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        row_second,
    ])
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}

fn build_kpi_cell<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
    primary: String,
    sub: String,
    val_color: iced::Color,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::column![
            iced::widget::text(label)
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text(primary)
                .font(crate::views::FONT_MONO_BOLD)
                .size(14)
                .color(val_color)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::text(sub)
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(2),
    )
    .padding([7, 10])
    .width(iced::Length::FillPortion(1))
    .into()
}

fn build_kpi_first_row<'a>(
    p: crate::theme::KilnPalette,
    mt: &'a crate::core::MergeTrainStatusView,
) -> iced::Element<'a, crate::shell::Message> {
    let m = &mt.metrics;
    let in_flight = crate::core::merge_train_in_flight_count(mt);
    let queued = mt.queue.len();
    let avg_wait_ms = m.total_wait_ms.checked_div(m.landed_total).unwrap_or(0);

    iced::widget::row![
        build_kpi_cell(
            p,
            "IN-FLIGHT / Q",
            format!("{in_flight} RUN / {queued} WAIT"),
            format!("{} enqueued total", m.enqueued_total),
            if in_flight > 0 { p.info } else { p.foreground },
        ),
        iced::widget::vertical_rule(1).style(crate::theme::hairline_rule_style(p)),
        build_kpi_cell(
            p,
            "LANDED (AVG WAIT)",
            format!(
                "{} ({})",
                m.landed_total,
                crate::core::format_compact_duration_ms(avg_wait_ms)
            ),
            format!(
                "total wait {}",
                crate::core::format_compact_duration_ms(m.total_wait_ms)
            ),
            if m.landed_total > 0 {
                p.success
            } else {
                p.foreground
            },
        ),
        iced::widget::vertical_rule(1).style(crate::theme::hairline_rule_style(p)),
        build_kpi_cell(
            p,
            "CI RUNS / DRIFT",
            format!(
                "{} / {} drift",
                m.batch_ci_runs_total, m.target_drift_invalidations_total
            ),
            "speculative runs / target moves".to_owned(),
            if m.target_drift_invalidations_total > 0 {
                p.warning
            } else {
                p.foreground
            },
        ),
    ]
    .height(iced::Length::Fixed(76.0))
    .width(iced::Length::Fill)
    .into()
}

fn build_kpi_second_row<'a>(
    p: crate::theme::KilnPalette,
    m: &crate::core::MergeTrainMetricsView,
) -> iced::Element<'a, crate::shell::Message> {
    let ejected_total = m
        .bisect_ejected_total
        .saturating_add(m.logic_kickback_total);

    iced::widget::row![
        build_kpi_cell(
            p,
            "EJECTED (PAIR)",
            format!(
                "{ejected_total} ({} pair)",
                m.interacting_pair_ejected_total
            ),
            format!(
                "{} bisect · {} logic",
                m.bisect_ejected_total, m.logic_kickback_total
            ),
            if ejected_total > 0 {
                p.danger
            } else {
                p.foreground
            },
        ),
        iced::widget::vertical_rule(1).style(crate::theme::hairline_rule_style(p)),
        build_kpi_cell(
            p,
            "AUTOFIX / ITER",
            format!(
                "{} / {} iter",
                m.mechanical_autofix_total, m.conflict_iterations_total
            ),
            "allowlisted mechanical regen".to_owned(),
            if m.mechanical_autofix_total > 0 {
                p.info
            } else {
                p.foreground
            },
        ),
        iced::widget::vertical_rule(1).style(crate::theme::hairline_rule_style(p)),
        build_kpi_cell(
            p,
            "REORDERS / SYNC",
            format!(
                "{} / {} sync",
                m.conflict_aware_reorders_total, m.auto_dequeued_sync_total
            ),
            "conflict jumps / force-push deq".to_owned(),
            if m.conflict_aware_reorders_total > 0 {
                p.info
            } else {
                p.foreground
            },
        ),
    ]
    .height(iced::Length::Fixed(76.0))
    .width(iced::Length::Fill)
    .into()
}
