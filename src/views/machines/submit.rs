//! Slurm job row renderer and inline batch job submission form.

impl crate::shell::CockpitApp {
    pub(super) fn view_slurm_job_row<'a>(
        p: crate::theme::KilnPalette,
        job: &'a kiln_fleet_core::wire_types::SlurmJobSummaryDto,
        auth: &crate::core::CallerAuthContext<'_>,
        slurm_readiness: Option<&kiln_fleet_core::action_witnesses::SlurmReadiness>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let phase_tone = crate::core::classify_slurm_phase_tone(&job.phase);
        let short_corr = crate::core::abbreviate_id(&job.correlation_id, 10);
        let elapsed_limit =
            crate::core::format_slurm_elapsed_limit(job.elapsed_secs, job.time_limit_minutes);
        let tenant_str = job.tenant.as_deref().unwrap_or("-");
        let meta_strip = crate::views::wrap_row(vec![
            iced::widget::text(short_corr)
                .font(crate::views::FONT_MONO_BOLD)
                .size(12)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
            crate::views::signal_badge(p, crate::theme::SignalTone::Info, job.external_ref.clone()),
            crate::views::signal_badge(p, phase_tone, job.phase.to_uppercase()),
            iced::widget::text(&job.partition)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        ])
        .spacing(6.0)
        .line_spacing(4.0);

        let action_strip = Self::view_slurm_job_actions(p, job, auth, slurm_readiness);

        iced::widget::column![
            meta_strip,
            iced::widget::text(format!(
                "{}  ·  {} GPU / {} CPU / {} MiB  ·  tenant: {}  ·  {}",
                job.name, job.gpus, job.cpus, job.memory_mb, tenant_str, elapsed_limit
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            action_strip,
        ]
        .spacing(4)
        .width(iced::Length::Fill)
        .into()
    }

    fn view_slurm_job_actions<'a>(
        p: crate::theme::KilnPalette,
        job: &'a kiln_fleet_core::wire_types::SlurmJobSummaryDto,
        auth: &crate::core::CallerAuthContext<'_>,
        slurm_readiness: Option<&kiln_fleet_core::action_witnesses::SlurmReadiness>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let cancel_state = if crate::core::slurm_job_state_is_terminal(&job.phase) {
            job.phase.as_str()
        } else if !job.state.trim().is_empty() {
            job.state.as_str()
        } else {
            job.phase.as_str()
        };
        let cancel_msg = crate::core::prove_slurm_cancel(
            auth,
            slurm_readiness,
            &job.correlation_id,
            cancel_state,
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::CancelSlurmJob {
                witness,
                external_ref: job.external_ref.clone(),
                reason: crate::core::DEFAULT_SLURM_CANCEL_REASON.to_owned(),
            })
        });
        crate::views::wrap_row(vec![
            iced::widget::button(
                iced::widget::text("TAIL LOG")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([4, 9])
            .on_press(crate::shell::Message::SelectSlurmJob(
                job.external_ref.clone(),
            ))
            .into(),
            iced::widget::button(
                iced::widget::text("CANCEL")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([4, 9])
            .on_press_maybe(cancel_msg)
            .into(),
        ])
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
    }

    pub(super) fn view_slurm_submit_form<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        slurm_opt: Option<&'a kiln_fleet_core::wire_types::SlurmClusterStatusDto>,
        is_slurm_enabled: bool,
    ) -> iced::Element<'a, crate::shell::Message> {
        let part_placeholder = slurm_opt
            .and_then(|s| s.default_partition.as_deref())
            .unwrap_or("partition");
        let submit_proof = self.prove_slurm_submit_form();
        let is_submit_enabled = submit_proof.is_ok();
        let submit_hint = if !is_slurm_enabled {
            Some(
                "Slurm is unconfigured or disabled on coordinator — batch submission unavailable."
                    .to_owned(),
            )
        } else {
            submit_proof.err()
        };

        let mut submit_col = iced::widget::column![
            iced::widget::row![
                iced::widget::text("SUBMIT BATCH JOB")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.foreground),
                iced::widget::horizontal_space(),
                iced::widget::text("POST /v1/slurm/submit")
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            ]
            .align_y(iced::Alignment::Center),
            self.view_slurm_resource_inputs(p, part_placeholder),
            self.view_slurm_command_row(p, is_submit_enabled),
        ]
        .spacing(6);

        if let Some(hint) = submit_hint {
            submit_col = submit_col.push(
                iced::widget::text(hint)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            );
        }

        iced::widget::container(submit_col)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .style(crate::theme::table_head_style(p))
            .into()
    }

    fn view_slurm_resource_inputs<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        part_placeholder: &'a str,
    ) -> iced::Element<'a, crate::shell::Message> {
        let form = &self.slurm_submit_form;
        let make_field = |label: &'static str,
                          placeholder: &'a str,
                          val: &'a str,
                          portion: u16,
                          on_input: fn(String) -> crate::shell::Message| {
            iced::widget::column![
                iced::widget::text(label)
                    .font(crate::views::FONT_MONO)
                    .size(9)
                    .color(p.muted_foreground),
                iced::widget::text_input(placeholder, val)
                    .style(crate::theme::input_style(p))
                    .on_input(on_input)
                    .padding([5, 8])
                    .size(11)
                    .width(iced::Length::Fill),
            ]
            .spacing(3)
            .width(iced::Length::FillPortion(portion))
        };
        iced::widget::row![
            make_field(
                "PARTITION",
                part_placeholder,
                &form.partition,
                2,
                crate::shell::Message::SlurmPartitionChanged,
            ),
            make_field(
                "CPUS",
                "cpus",
                &form.cpus,
                1,
                crate::shell::Message::SlurmCpusChanged,
            ),
            make_field(
                "MEM (MB)",
                "mem_mb",
                &form.mem_mb,
                1,
                crate::shell::Message::SlurmMemChanged,
            ),
            make_field(
                "GPUS",
                "gpus",
                &form.gpus,
                1,
                crate::shell::Message::SlurmGpusChanged,
            ),
            make_field(
                "TIME (MIN)",
                "time_min",
                &form.time_min,
                1,
                crate::shell::Message::SlurmTimeChanged,
            ),
        ]
        .spacing(6)
        .align_y(iced::Alignment::End)
        .width(iced::Length::Fill)
        .into()
    }

    fn view_slurm_command_row(
        &self,
        p: crate::theme::KilnPalette,
        is_submit_enabled: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
        iced::widget::row![
            iced::widget::text_input(
                "command (e.g. nix build .#check)",
                &self.slurm_submit_form.command,
            )
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::SlurmCommandChanged)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::Fill),
            iced::widget::button(
                iced::widget::text("SUBMIT BATCH JOB")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([5, 11])
            .on_press_maybe(is_submit_enabled.then_some(crate::shell::Message::SubmitSlurmJobForm)),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill)
        .into()
    }
}
