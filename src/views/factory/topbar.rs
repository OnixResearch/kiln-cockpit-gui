//! Compact 34px Factorio/Mindustry top resource & telemetry HUD ribbon.

impl crate::shell::CockpitApp {
    pub(super) fn render_factory_topbar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let avail_hosts = self
            .snapshot
            .machines
            .iter()
            .filter(|m| m.health.eq_ignore_ascii_case("available") && !m.draining)
            .count();
        let free_slots: u64 = self.snapshot.machines.iter().map(|m| m.free_slots).sum();
        let cap_slots: u64 = self.snapshot.machines.iter().map(|m| m.cap_slots).sum();
        let inbox_count = crate::core::upgrade::build_inbox_items(&self.snapshot).len();
        let (slurm_active, slurm_total) =
            crate::core::count_slurm_active_jobs(self.snapshot.slurm_status.as_ref());
        let is_firing = crate::core::active_attempt_count(&self.snapshot.attempts) > 0
            || self.snapshot.dispatch_state.eq_ignore_ascii_case("running");
        let is_paused = self.snapshot.dispatch_state.eq_ignore_ascii_case("paused");

        let auth = self.caller_auth_context();
        let dispatch_msg = crate::core::prove_dispatch_toggle(
            &auth,
            &self.snapshot.dispatch_state,
            !is_paused,
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(
                crate::core::PendingMutation::DispatchPause { witness },
            )
        });
        let dispatch_label = iced::widget::text(if is_paused { "RESUME" } else { "PAUSE FLEET" })
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None);
        let dispatch_btn: iced::Element<'_, crate::shell::Message> = if is_paused {
            iced::widget::button(dispatch_label)
                .style(crate::theme::primary_button_style(p))
                .padding([4, 9])
                .on_press_maybe(dispatch_msg)
                .into()
        } else {
            iced::widget::button(dispatch_label)
                .style(crate::theme::danger_button_style(p))
                .padding([4, 9])
                .on_press_maybe(dispatch_msg)
                .into()
        };

        let stream_dot = if self.sse_live { p.success } else { p.warning };
        let stream_txt = if self.sse_live {
            format!("SSE · RV {}", self.snapshot.head_rv)
        } else {
            format!("POLL · RV {}", self.snapshot.head_rv)
        };

        let bar = crate::views::wrap_row(vec![
            iced::widget::row![
                crate::theme::brand_mark(is_firing, 18.0),
                iced::widget::text("KILN FACTORY")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .into(),
            ribbon_metric(
                p,
                "HOSTS",
                format!("{avail_hosts}/{}", self.snapshot.machines.len()),
                if avail_hosts > 0 { p.success } else { p.danger },
            ),
            ribbon_metric(
                p,
                "SLOTS",
                format!("{free_slots}/{cap_slots}"),
                if free_slots > 0 { p.foreground } else { p.warning },
            ),
            ribbon_metric(p, "CLAIMS", format!("{}", self.snapshot.claims.len()), p.foreground),
            ribbon_metric(p, "WORK", format!("{}", self.snapshot.work.len()), p.foreground),
            ribbon_metric(p, "SLURM", format!("{slurm_active}/{slurm_total}"), p.info),
            ribbon_metric(
                p,
                "INBOX",
                format!("{inbox_count}"),
                if inbox_count > 0 { crate::theme::BRAND_RED } else { p.muted_foreground },
            ),
            iced::widget::row![
                crate::theme::status_dot(stream_dot, 6.0),
                iced::widget::text(stream_txt)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(stream_dot)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(iced::Alignment::Center)
            .into(),
            small_btn(p, "FIT [F]", crate::shell::Message::Ui(crate::shell::UiMsg::FactoryFit)),
            small_btn(p, "CMD [K]", crate::shell::Message::Ui(crate::shell::UiMsg::OpenPalette)),
            small_btn(
                p,
                if self.dark_mode { "PAPER" } else { "DARK" },
                crate::shell::Message::ToggleTheme,
            ),
            dispatch_btn,
        ])
        .spacing(10.0)
        .line_spacing(4.0);

        iced::widget::container(bar)
            .padding([5, 12])
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }
}

fn ribbon_metric<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
    value: String,
    color: iced::Color,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text(label)
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::text(value)
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(color)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .into()
}

fn small_btn<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
    msg: crate::shell::Message,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::button(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::secondary_button_style(p))
    .padding([4, 8])
    .on_press(msg)
    .into()
}
