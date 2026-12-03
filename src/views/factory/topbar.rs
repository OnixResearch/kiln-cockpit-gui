//! Single-row 34px Command Ribbon with cached O(1) fleet counts, live filter, and controls.

impl crate::shell::CockpitApp {
    pub(super) fn render_deck_topbar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let sum = &self.hud.deck_summary;
        let is_paused = self.snapshot.dispatch_state.eq_ignore_ascii_case("paused");
        let is_firing = sum.active_attempts > 0
            || self.snapshot.dispatch_state.eq_ignore_ascii_case("running");

        let dispatch_btn = self.render_dispatch_toggle_btn(p, is_paused);
        let stream_dot = if self.sse_live { p.success } else { p.warning };
        let stream_txt = if self.sse_live {
            format!("SSE RV {}", self.snapshot.head_rv)
        } else {
            format!("POLL RV {}", self.snapshot.head_rv)
        };

        let filter_input = iced::widget::text_input("Filter all panes (/)", &self.filter)
            .id(crate::shell::entry::filter_input_id())
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::FilterChanged)
            .padding([3, 8])
            .size(10)
            .width(iced::Length::Fixed(180.0));

        let bar = crate::views::wrap_row(vec![
            iced::widget::row![
                crate::theme::brand_mark(is_firing, 18.0),
                iced::widget::text("KILN COMMAND")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .into(),
            metric_pill(
                p,
                "HOSTS",
                format!("{}/{}", sum.avail_hosts, sum.total_hosts),
                if sum.avail_hosts > 0 { p.success } else { p.danger },
            ),
            metric_pill(
                p,
                "SLOTS",
                format!("{}/{}", sum.free_slots, sum.cap_slots),
                if sum.free_slots > 0 { p.foreground } else { p.warning },
            ),
            metric_pill(p, "PANES", format!("{}", sum.live_panes), p.info),
            metric_pill(p, "CLAIMS", format!("{}", sum.active_claims), p.foreground),
            metric_pill(p, "WORK", format!("{}", sum.total_work), p.foreground),
            metric_pill(
                p,
                "INBOX",
                format!("{}", sum.inbox_count),
                if sum.inbox_count > 0 {
                    crate::theme::BRAND_RED
                } else {
                    p.muted_foreground
                },
            ),
            filter_input.into(),
            iced::widget::row![
                crate::theme::status_dot(stream_dot, 6.0),
                iced::widget::text(stream_txt)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(stream_dot)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .into(),
            compact_btn(
                p,
                "CMD [K]",
                crate::shell::Message::Ui(crate::shell::UiMsg::OpenPalette),
            ),
            compact_btn(
                p,
                if self.dark_mode { "PAPER" } else { "DARK" },
                crate::shell::Message::ToggleTheme,
            ),
            dispatch_btn,
        ])
        .spacing(8.0)
        .line_spacing(4.0);

        iced::widget::container(bar)
            .padding([5, 10])
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn render_dispatch_toggle_btn(
        &self,
        p: crate::theme::KilnPalette,
        is_paused: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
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
        let label = iced::widget::text(if is_paused { "RESUME" } else { "PAUSE FLEET" })
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None);
        if is_paused {
            iced::widget::button(label)
                .style(crate::theme::primary_button_style(p))
                .padding([3, 8])
                .on_press_maybe(dispatch_msg)
                .into()
        } else {
            iced::widget::button(label)
                .style(crate::theme::danger_button_style(p))
                .padding([3, 8])
                .on_press_maybe(dispatch_msg)
                .into()
        }
    }
}

fn metric_pill<'a>(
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
            .size(10)
            .color(color)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(3)
    .align_y(iced::Alignment::Center)
    .into()
}

fn compact_btn<'a>(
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
    .padding([3, 7])
    .on_press(msg)
    .into()
}
