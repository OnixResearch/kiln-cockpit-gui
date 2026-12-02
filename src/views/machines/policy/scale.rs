//! Compute autoscaling provider selector, observation readout, and plan/apply controls.

impl crate::shell::CockpitApp {
    pub(super) fn view_compute_scale_section(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let (queue_depth, active_workers, idle_workers, pressure_permille) =
            crate::shell::live_scale_observation(&self.snapshot);
        let provider_row = self.view_scale_provider_row(p);
        let scale_info = self.view_scale_info_row(
            p,
            (queue_depth, active_workers, idle_workers, pressure_permille),
        );

        let is_slurm_enabled = self
            .snapshot
            .slurm_status
            .as_ref()
            .is_some_and(|s| s.configured && s.enabled);
        let scale_apply_msg = crate::core::prove_compute_scale_apply(
            &auth,
            crate::core::DEFAULT_AUTOSCALE_POOL_ID,
            self.compute_scale_provider,
            is_slurm_enabled,
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(
                crate::core::PendingMutation::ApplyComputeScale {
                    witness,
                    min_workers: crate::core::DEFAULT_AUTOSCALE_MIN_WORKERS,
                    max_workers: crate::core::DEFAULT_AUTOSCALE_MAX_WORKERS,
                    queue_depth,
                    active_workers,
                    idle_workers,
                    pressure_permille,
                },
            )
        });
        let scale_actions = crate::views::wrap_row(vec![
            iced::widget::button(
                iced::widget::text("SCALE PLAN")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .on_press(crate::shell::Message::PlanComputeScale)
            .into(),
            iced::widget::button(
                iced::widget::text("SCALE APPLY")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([5, 10])
            .on_press_maybe(scale_apply_msg)
            .into(),
        ])
        .spacing(8.0)
        .line_spacing(6.0);

        iced::widget::container(
            iced::widget::column![provider_row, scale_info, scale_actions].spacing(8),
        )
        .padding([10, 16])
        .width(iced::Length::Fill)
        .into()
    }

    fn view_scale_provider_row(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut provider_items: Vec<iced::Element<'_, crate::shell::Message>> =
            Vec::with_capacity(crate::core::COMPUTE_SCALE_PROVIDERS.len() + 1);
        provider_items.push(
            iced::widget::text("PROVIDER")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
        for kind in crate::core::COMPUTE_SCALE_PROVIDERS {
            let is_active = self.compute_scale_provider == kind;
            provider_items.push(
                iced::widget::button(
                    iced::widget::text(crate::core::compute_provider_label(kind))
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::action_button_style(p, is_active))
                .padding([3, 8])
                .on_press(crate::shell::Message::SelectComputeScaleProvider(kind))
                .into(),
            );
        }
        crate::views::wrap_row(provider_items)
            .spacing(6.0)
            .line_spacing(4.0)
            .into()
    }

    fn view_scale_info_row(
        &self,
        p: crate::theme::KilnPalette,
        obs: (u32, u32, u32, u16),
    ) -> iced::Element<'_, crate::shell::Message> {
        let (queue_depth, active_workers, idle_workers, pressure_permille) = obs;
        let selected_provider_wire =
            crate::core::compute_provider_wire_str(self.compute_scale_provider);
        let mut scale_info = iced::widget::row![
            iced::widget::text("COMPUTE SCALE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

        if let Some(dec) = &self.autoscale_decision {
            let tone = match dec.action.as_str() {
                "scale_up" => crate::theme::SignalTone::Success,
                "scale_down" => crate::theme::SignalTone::Info,
                "budget_capped" => crate::theme::SignalTone::Danger,
                "cooldown_active" => crate::theme::SignalTone::Warning,
                _ => crate::theme::SignalTone::Queued,
            };
            scale_info = scale_info
                .push(crate::views::signal_badge(
                    p,
                    tone,
                    dec.action.to_uppercase(),
                ))
                .push(
                    iced::widget::text(format!(
                        "{}  {} -> {} (delta {})  ·  {}",
                        dec.pool_id, dec.current_workers, dec.target_workers, dec.delta, dec.reason
                    ))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
                );
        } else {
            scale_info = scale_info.push(
                iced::widget::text(format!(
                    "POOL {} ({}) · bounds {}..={} · q={} act={} idle={} p={}%",
                    crate::core::DEFAULT_AUTOSCALE_POOL_ID,
                    selected_provider_wire,
                    crate::core::DEFAULT_AUTOSCALE_MIN_WORKERS,
                    crate::core::DEFAULT_AUTOSCALE_MAX_WORKERS,
                    queue_depth,
                    active_workers,
                    idle_workers,
                    pressure_permille / 10,
                ))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
            );
        }
        scale_info.into()
    }
}
