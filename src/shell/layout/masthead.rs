//! Page header: view title, dispatch control, modules toggle, and telemetry badge strip.

impl crate::shell::CockpitApp {
    pub(crate) fn render_page_header(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let spec = crate::core::module_spec(self.tab);
        let top_row = crate::views::wrap_row(vec![
            iced::widget::column![
                iced::widget::text(spec.kicker)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                iced::widget::text(spec.title)
                    .font(crate::views::FONT_SANS_BOLD)
                    .size(22)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            ]
            .spacing(2)
            .into(),
            self.render_header_controls(p),
        ])
        .spacing(12.0)
        .line_spacing(6.0)
        .justify_between(true);

        iced::widget::column![
            top_row,
            crate::views::wrap_row(self.render_header_telemetry(p))
                .spacing(8.0)
                .line_spacing(6.0),
        ]
        .spacing(8)
        .width(iced::Length::Fill)
        .into()
    }

    fn render_header_controls(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let is_paused = self.snapshot.dispatch_state == "paused";
        let dispatch_tone = if is_paused {
            crate::theme::SignalTone::Warning
        } else if self.snapshot.dispatch_state == "running" {
            crate::theme::SignalTone::Success
        } else {
            crate::theme::SignalTone::Queued
        };
        let dispatch_badge = crate::views::signal_badge(
            p,
            dispatch_tone,
            format!("DISPATCH: {}", self.snapshot.dispatch_state.to_uppercase()),
        );
        let auth = self.caller_auth_context();
        let dispatch_btn = iced::widget::button(
            iced::widget::text(if is_paused { "RESUME" } else { "PAUSE" })
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_paused))
        .padding([6, 12])
        .on_press_maybe(
            crate::core::prove_dispatch_toggle(&auth, &self.snapshot.dispatch_state, !is_paused)
                .ok()
                .map(|witness| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::DispatchPause { witness },
                    )
                }),
        );
        let chevron = if self.modules_drawer_open { "^" } else { "v" };
        let modules_btn_label = format!(
            "MODULES ({}/{}) {chevron}",
            self.modules.enabled_tabs().len(),
            crate::core::COCKPIT_MODULES.len()
        );
        let modules_btn = iced::widget::button(
            iced::widget::text(modules_btn_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(
            p,
            self.modules_drawer_open,
        ))
        .padding([6, 12])
        .on_press(crate::shell::Message::ToggleModulesDrawer);

        iced::widget::row![modules_btn, dispatch_badge, dispatch_btn]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into()
    }

    fn render_header_telemetry(
        &self,
        p: crate::theme::KilnPalette,
    ) -> Vec<iced::Element<'_, crate::shell::Message>> {
        let mut badges: Vec<iced::Element<'_, crate::shell::Message>> = Vec::with_capacity(6);
        badges.push(self.render_connection_pill(p));
        badges.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("RV:{}", self.snapshot.head_rv),
        ));
        badges.push(self.render_finalizers_badge(p));
        if let Some(whoami) = &self.snapshot.whoami {
            let (badge_label, badge_tone) = crate::core::format_whoami_badge(whoami);
            badges.push(crate::views::signal_badge(p, badge_tone, badge_label));
        }
        if let Some(wi) = &self.snapshot.workload_identity {
            let kid_label = wi.active_kid.as_deref().map_or_else(
                || "none".to_owned(),
                |kid| crate::core::abbreviate_id(kid, 8),
            );
            badges.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                format!("OIDC {kid_label} ({}K)", wi.key_count),
            ));
        }
        let pending_approvals = self
            .snapshot
            .approvals
            .iter()
            .filter(|a| a.status.eq_ignore_ascii_case("pending"))
            .count();
        if pending_approvals > 0 {
            badges.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Warning,
                format!("PR:{pending_approvals}"),
            ));
        }
        badges
    }

    fn render_connection_pill(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let now_ms = crate::client::unix_now_ms();
        let (is_live, fresh_text) =
            match crate::core::check_freshness(self.snapshot.observed_at_ms, now_ms) {
                Ok(age_ms) => (true, format!("{}S AGO", age_ms / 1_000)),
                Err(_) => (false, "STALE".to_owned()),
            };
        let stream_mode = if self.sse_live { "LIVE SSE" } else { "POLL 2S" };
        let dot_color = if is_live { p.success } else { p.danger };
        iced::widget::container(
            iced::widget::row![
                crate::theme::status_dot(dot_color, 7.0),
                iced::widget::text(format!("{stream_mode} · {fresh_text}"))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(dot_color)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        )
        .padding([5, 10])
        .style(crate::theme::connection_pill_style(p, is_live))
        .into()
    }

    fn render_finalizers_badge(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let active_finalizers = self.snapshot.finalizers.len();
        let stuck_finalizers = self
            .snapshot
            .finalizers
            .iter()
            .filter(|f| f.phase.eq_ignore_ascii_case("finalizer_stuck"))
            .count();
        let (fin_tone, fin_label) = if stuck_finalizers > 0 {
            (
                crate::theme::SignalTone::Danger,
                format!("FINALIZERS:{active_finalizers} ({stuck_finalizers} STUCK)"),
            )
        } else if active_finalizers > 0 {
            (
                crate::theme::SignalTone::Warning,
                format!("FINALIZERS:{active_finalizers}"),
            )
        } else {
            (crate::theme::SignalTone::Queued, "FINALIZERS:0".to_owned())
        };
        crate::views::signal_badge(p, fin_tone, fin_label)
    }
}
