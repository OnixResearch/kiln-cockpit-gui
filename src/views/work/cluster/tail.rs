//! Live Slurm job log inspector right pane.

fn meta_badges<'a>(
    p: crate::theme::KilnPalette,
    j: &kiln_fleet_core::wire_types::SlurmJobSummaryDto,
) -> iced::Element<'a, crate::shell::Message> {
    let phase_tone = crate::core::classify_slurm_phase_tone(&j.phase);
    let elapsed_txt = crate::core::format_slurm_elapsed_limit(j.elapsed_secs, j.time_limit_minutes);
    let node_txt = j.node_list.as_deref().unwrap_or("unassigned");
    let exit_txt = j
        .exit_code
        .map_or_else(|| "running".to_owned(), |rc| rc.to_string());
    crate::views::wrap_row(vec![
        crate::views::signal_badge(p, phase_tone, format!("{} ({})", j.state, j.phase)),
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("PART: {}", j.partition),
        ),
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("NODE: {node_txt}"),
        ),
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("TIME: {elapsed_txt}"),
        ),
        crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("EXIT: {exit_txt}"),
        ),
    ])
    .spacing(6.0)
    .line_spacing(4.0)
    .into()
}

fn stream_bar<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    external_ref: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = [
        crate::core::SlurmLogStream::Both,
        crate::core::SlurmLogStream::Stdout,
        crate::core::SlurmLogStream::Stderr,
    ]
    .into_iter()
    .map(|st| {
        iced::widget::button(
            iced::widget::text(st.label())
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            app.slurm_log_stream == st,
        ))
        .padding([4, 9])
        .on_press(crate::shell::Message::SetSlurmLogStream(st))
        .into()
    })
    .collect();

    items.push(
        iced::widget::button(
            iced::widget::text("COPY LOG")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 9])
        .on_press(crate::shell::Message::CopySlurmJobLog)
        .into(),
    );
    items.push(
        iced::widget::button(
            iced::widget::text("POLL NOW")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 9])
        .on_press(crate::shell::Message::SelectSlurmJob(
            external_ref.to_owned(),
        ))
        .into(),
    );

    crate::views::wrap_row(items)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn log_viewport<'a>(log_text: String) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::scrollable(
            iced::widget::container(
                iced::widget::text(log_text)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(crate::theme::EDITOR_FG)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            )
            .padding(iced::Padding {
                top: 0.0,
                right: 10.0,
                bottom: 0.0,
                left: 0.0,
            })
            .width(iced::Length::Fill),
        )
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .spacing(2),
        ))
        .style(crate::theme::sidebar_scrollable_style())
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(340.0)),
    )
    .padding(10)
    .width(iced::Length::Fill)
    .style(crate::theme::terminal_panel_style())
    .into()
}

fn detail_body<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::SlurmJobDetailView,
) -> iced::Element<'a, crate::shell::Message> {
    let j = &detail.job;
    let log_text = crate::core::format_slurm_job_log_text(detail, app.slurm_log_stream);
    iced::widget::container(
        iced::widget::column![
            iced::widget::text(format!("{}  [{}]", j.name, j.correlation_id))
                .font(crate::views::FONT_SANS_SEMI)
                .size(12)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            meta_badges(p, j),
            stream_bar(app, p, &j.external_ref),
            log_viewport(log_text),
        ]
        .spacing(8)
        .width(iced::Length::Fill),
    )
    .padding(12)
    .width(iced::Length::Fill)
    .into()
}

pub(super) fn render_panel(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let selected_subtitle = match (&app.slurm_selected_job_id, app.slurm_job_detail_loading) {
        (Some(id), true) => format!("#{} · LOADING…", crate::core::abbreviate_id(id, 14)),
        (Some(id), false) => format!("#{}", crate::core::abbreviate_id(id, 14)),
        (None, _) => "NO JOB SELECTED".to_owned(),
    };

    let mut col = iced::widget::column![
        crate::views::panel_header(p, "LIVE SLURM LOG TAIL", selected_subtitle),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ]
    .width(iced::Length::Fill);

    if let Some(err) = &app.slurm_job_detail_error {
        col = col.push(
            iced::widget::container(
                iced::widget::text(format!("LOG FETCH NOTICE: {err}"))
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.danger)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            )
            .padding([8, 12])
            .width(iced::Length::Fill)
            .style(crate::theme::error_banner_style(p)),
        );
    }

    if let Some(detail) = &app.slurm_job_detail {
        col = col.push(detail_body(app, p, detail));
    } else {
        col = col.push(
            iced::widget::container(
                iced::widget::text(
                    "Select any Slurm job on the left (or enter a Job ID above) to watch its live stdout/stderr tail here.",
                )
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            )
            .padding(16)
            .width(iced::Length::Fill),
        );
    }

    iced::widget::container(col)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
