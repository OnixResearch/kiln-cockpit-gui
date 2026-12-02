//! Slurm cluster status header, partition cards, and active jobs container.

impl crate::shell::CockpitApp {
    pub(super) fn view_slurm_cluster_panel(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let slurm_opt = self.snapshot.slurm_status.as_ref();
        let slurm_readiness = crate::core::slurm_readiness_from_status(slurm_opt);
        let is_slurm_enabled = slurm_opt.is_some_and(|s| s.configured && s.enabled);

        let mut panel = iced::widget::column![
            crate::views::panel_header(
                p,
                "SLURM CLUSTER",
                "GET /V1/SLURM/STATUS · POST /V1/SLURM/{SUBMIT,JOBS/:ID/CANCEL}",
            ),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            Self::view_slurm_status_header(p, slurm_opt),
        ];

        if let Some(slurm) = slurm_opt
            && !slurm.partitions.is_empty()
        {
            panel = panel
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(Self::view_slurm_partitions_section(p, &slurm.partitions));
        }

        if let Some(slurm) = slurm_opt
            && !slurm.jobs.is_empty()
        {
            panel = panel
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(Self::view_slurm_jobs_section(
                    p,
                    &slurm.jobs,
                    &auth,
                    slurm_readiness.as_ref(),
                ));
        } else if is_slurm_enabled {
            panel = panel
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(
                    iced::widget::container(
                        iced::widget::text("No active or recent Slurm jobs.")
                            .font(crate::views::FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    )
                    .padding([8, 16]),
                );
        }

        panel = panel
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(self.view_slurm_submit_form(p, slurm_opt, is_slurm_enabled));

        iced::widget::container(panel)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_slurm_jobs_section<'a>(
        p: crate::theme::KilnPalette,
        jobs: &'a [kiln_fleet_core::wire_types::SlurmJobSummaryDto],
        auth: &crate::core::CallerAuthContext<'_>,
        slurm_readiness: Option<&kiln_fleet_core::action_witnesses::SlurmReadiness>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut jobs_col = iced::widget::column![
            iced::widget::text("SLURM JOBS")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground),
        ]
        .spacing(6);
        for job in jobs {
            jobs_col = jobs_col.push(Self::view_slurm_job_row(p, job, auth, slurm_readiness));
        }
        iced::widget::container(jobs_col)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_slurm_status_header<'a>(
        p: crate::theme::KilnPalette,
        slurm_opt: Option<&'a kiln_fleet_core::wire_types::SlurmClusterStatusDto>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut status_items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(4);
        match slurm_opt {
            Some(slurm) if slurm.enabled => {
                let cluster = slurm.cluster.as_deref().unwrap_or("default");
                status_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Success,
                    format!("SLURM ONLINE · {cluster}"),
                ));
                status_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    format!("JOBS {}/{}", slurm.active_jobs, slurm.max_in_flight),
                ));
                if let Some(def_part) = slurm.default_partition.as_deref() {
                    status_items.push(
                        iced::widget::text(format!("DEFAULT: {def_part}"))
                            .font(crate::views::FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .into(),
                    );
                }
            }
            Some(slurm) if slurm.configured => {
                let cluster = slurm.cluster.as_deref().unwrap_or("default");
                status_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Warning,
                    format!("SLURM DISABLED · {cluster}"),
                ));
            }
            _ => {
                status_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Queued,
                    "SLURM UNCONFIGURED".to_owned(),
                ));
            }
        }
        if let Some(err) = slurm_opt.and_then(|s| s.error.as_deref()) {
            status_items.push(
                iced::widget::text(format!("ERR: {err}"))
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.danger)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
            );
        }
        iced::widget::container(
            crate::views::wrap_row(status_items)
                .spacing(8.0)
                .line_spacing(4.0),
        )
        .padding([10, 16])
        .width(iced::Length::Fill)
        .into()
    }

    fn view_slurm_partitions_section<'a>(
        p: crate::theme::KilnPalette,
        partitions: &'a [kiln_fleet_core::wire_types::SlurmPartitionDto],
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut card_items: Vec<iced::Element<'a, crate::shell::Message>> =
            Vec::with_capacity(partitions.len());
        for part in partitions {
            let state_tone = crate::core::classify_slurm_partition_tone(&part.state);
            let card_body = iced::widget::column![
                iced::widget::row![
                    iced::widget::text(&part.name)
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(12)
                        .color(p.foreground)
                        .wrapping(iced::widget::text::Wrapping::None),
                    crate::views::signal_badge(p, state_tone, part.state.to_uppercase()),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
                iced::widget::text(format!(
                    "NODES {}/{} IDLE  ·  GPUS {}/{} FREE",
                    part.nodes_idle, part.nodes_total, part.gpus_idle, part.gpus_total
                ))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::text(format!(
                    "CPUS {}/{}  ·  MAX {}",
                    part.cpus_idle,
                    part.cpus_total,
                    crate::core::format_slurm_max_time(part.max_time_minutes)
                ))
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(3);
            card_items.push(
                iced::widget::button(iced::widget::container(card_body).padding([6, 10]))
                    .style(crate::theme::secondary_button_style(p))
                    .padding(0)
                    .on_press(crate::shell::Message::SlurmPartitionChanged(
                        part.name.clone(),
                    ))
                    .into(),
            );
        }
        iced::widget::container(
            iced::widget::column![
                iced::widget::text("PARTITIONS")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
                crate::views::wrap_row(card_items)
                    .spacing(8.0)
                    .line_spacing(6.0),
            ]
            .spacing(6),
        )
        .padding([10, 16])
        .width(iced::Length::Fill)
        .into()
    }
}
