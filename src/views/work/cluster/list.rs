//! Live Slurm jobs queue left pane.

fn filter_bar(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let filter_pills = [
        crate::core::SlurmJobFilter::All,
        crate::core::SlurmJobFilter::Running,
        crate::core::SlurmJobFilter::Pending,
        crate::core::SlurmJobFilter::Terminal,
    ];
    let mut items: Vec<iced::Element<'_, crate::shell::Message>> = filter_pills
        .into_iter()
        .map(|fk| {
            iced::widget::button(
                iced::widget::text(fk.label())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(
                p,
                app.slurm_job_filter == fk,
            ))
            .padding([4, 9])
            .on_press(crate::shell::Message::SetSlurmJobFilter(fk))
            .into()
        })
        .collect();

    items.push(
        iced::widget::row![
            iced::widget::text_input("Job ID…", &app.slurm_lookup_job_input)
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::SlurmLookupJobInputChanged)
                .on_submit(crate::shell::Message::InspectSlurmLookupJob)
                .padding([4, 8])
                .size(10)
                .width(iced::Length::Fixed(104.0)),
            iced::widget::button(
                iced::widget::text("INSPECT")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([4, 9])
            .on_press(crate::shell::Message::InspectSlurmLookupJob),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .into(),
    );

    iced::widget::container(crate::views::wrap_row(items).spacing(6.0).line_spacing(6.0))
        .padding([8, 12])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}

fn empty_notice<'a>(p: crate::theme::KilnPalette) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::column![
            iced::widget::text("No active or matching Slurm jobs in queue.")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground),
            iced::widget::text(
                "Submit a batch job above, launch a Cairn DAG from 06 CAIRN & PROJECTS, or enter a historical Job ID to inspect its logs.",
            )
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(6),
    )
    .padding(16)
    .width(iced::Length::Fill)
    .into()
}

fn cancel_action(
    job: &kiln_fleet_core::wire_types::SlurmJobSummaryDto,
    auth: &crate::core::CallerAuthContext<'_>,
    readiness: Option<&kiln_fleet_core::action_witnesses::SlurmReadiness>,
) -> Option<crate::shell::Message> {
    let cancel_state = if crate::core::slurm_job_state_is_terminal(&job.phase) {
        job.phase.as_str()
    } else if !job.state.trim().is_empty() {
        job.state.as_str()
    } else {
        job.phase.as_str()
    };
    crate::core::prove_slurm_cancel(auth, readiness, &job.correlation_id, cancel_state)
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::CancelSlurmJob {
                witness,
                external_ref: job.external_ref.clone(),
                reason: crate::core::DEFAULT_SLURM_CANCEL_REASON.to_owned(),
            })
        })
}

fn job_header_row<'a>(
    p: crate::theme::KilnPalette,
    job: &'a kiln_fleet_core::wire_types::SlurmJobSummaryDto,
    is_selected: bool,
    cancel_msg: Option<crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    let phase_tone = crate::core::classify_slurm_phase_tone(&job.phase);
    iced::widget::row![
        iced::widget::button(
            iced::widget::text(format!(
                "#{}",
                crate::core::abbreviate_id(&job.external_ref, 14)
            ))
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_selected))
        .padding([3, 8])
        .on_press(crate::shell::Message::SelectSlurmJob(
            job.external_ref.clone()
        )),
        iced::widget::text(crate::core::abbreviate_id(&job.name, 36))
            .font(crate::views::FONT_SANS_SEMI)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(iced::Length::Fill),
        crate::views::signal_badge(p, phase_tone, job.state.to_uppercase()),
        iced::widget::button(
            iced::widget::text("CANCEL")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::danger_button_style(p))
        .padding([3, 8])
        .on_press_maybe(cancel_msg),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn job_row<'a>(
    p: crate::theme::KilnPalette,
    job: &'a kiln_fleet_core::wire_types::SlurmJobSummaryDto,
    is_selected: bool,
    cancel_msg: Option<crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    let elapsed_txt =
        crate::core::format_slurm_elapsed_limit(job.elapsed_secs, job.time_limit_minutes);
    let node_txt = job.node_list.as_deref().unwrap_or("unassigned");
    let exit_txt = job
        .exit_code
        .map_or_else(String::new, |rc| format!(" · exit {rc}"));
    let reason_txt = job
        .reason
        .as_deref()
        .filter(|r| !r.trim().is_empty())
        .map_or_else(String::new, |r| format!(" · {r}"));
    let row_inner = iced::widget::column![
        job_header_row(p, job, is_selected, cancel_msg),
        iced::widget::text(format!(
            "{} · {}c / {} MiB · {} · {}{exit_txt}{reason_txt}",
            job.partition, job.cpus, job.memory_mb, elapsed_txt, node_txt
        ))
        .font(crate::views::FONT_MONO)
        .size(10)
        .color(p.muted_foreground)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(4)
    .width(iced::Length::Fill);

    let row_box = iced::widget::container(row_inner)
        .padding([8, 12])
        .width(iced::Length::Fill);
    if is_selected {
        row_box.style(crate::theme::table_head_style(p)).into()
    } else {
        row_box.into()
    }
}

pub(super) fn render_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    slurm: &'a kiln_fleet_core::wire_types::SlurmClusterStatusDto,
    auth: &crate::core::CallerAuthContext<'_>,
    readiness: Option<&kiln_fleet_core::action_witnesses::SlurmReadiness>,
) -> iced::Element<'a, crate::shell::Message> {
    let filtered_jobs: Vec<_> = slurm
        .jobs
        .iter()
        .filter(|j| crate::core::slurm_job_matches_filter(j, app.slurm_job_filter, &app.filter))
        .collect();

    let mut jobs_col = iced::widget::column![
        crate::views::panel_header(
            p,
            "LIVE SLURM JOBS QUEUE",
            format!("{} SHOWN / {} TOTAL", filtered_jobs.len(), slurm.jobs.len()),
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        filter_bar(app, p),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ]
    .width(iced::Length::Fill);

    if filtered_jobs.is_empty() {
        jobs_col = jobs_col.push(empty_notice(p));
    } else {
        for (idx, job) in filtered_jobs.iter().enumerate() {
            if idx > 0 {
                jobs_col = jobs_col.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            let is_selected =
                app.slurm_selected_job_id.as_deref() == Some(job.external_ref.as_str());
            let cancel_msg = cancel_action(job, auth, readiness);
            jobs_col = jobs_col.push(job_row(p, job, is_selected, cancel_msg));
        }
    }

    iced::widget::container(jobs_col)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
