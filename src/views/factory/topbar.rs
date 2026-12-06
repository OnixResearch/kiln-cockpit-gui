//! Single-row 34px Command Ribbon with cached O(1) fleet counts, live filter, and controls.

impl crate::shell::CockpitApp {
    pub(super) fn render_deck_topbar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let sum = &self.hud.deck_summary;
        let live_active = super::hotbar::live_active_pane_count(
            sum.active_attempts,
            &self.snapshot.panes,
            &self.snapshot.pane_meta,
        );
        let is_paused = self.snapshot.dispatch_state.eq_ignore_ascii_case("paused");
        let is_firing = live_active > 0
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
            metric_pill(
                p,
                "PANES",
                format!("{live_active}/{}", sum.live_panes),
                if live_active > 0 { p.info } else { p.foreground },
            ),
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

    pub(super) fn render_host_filter_bar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let active_filter = self.filter.trim();
        let all_active = active_filter.is_empty();

        let mut chips: Vec<iced::Element<'_, crate::shell::Message>> =
            Vec::with_capacity(self.snapshot.machines.len() + 3);

        chips.push(
            iced::widget::text("FLEET FILTER")
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );

        chips.push(host_filter_chip(
            p,
            None,
            "ALL FLEET",
            all_active,
            crate::shell::Message::FilterChanged(String::new()),
        ));

        for machine in &self.snapshot.machines {
            let is_active = active_filter.eq_ignore_ascii_case(&machine.name);
            let dot = super::hosts::host_status_color(p, machine);
            let next_query = next_host_filter_query(active_filter, &machine.name);
            chips.push(host_filter_chip(
                p,
                Some(dot),
                &machine.name,
                is_active,
                crate::shell::Message::FilterChanged(next_query),
            ));
        }

        if !all_active {
            chips.push(
                iced::widget::button(
                    iced::widget::text("CLEAR")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(9)
                        .color(crate::theme::BRAND_RED)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .style(crate::theme::ghost_button_style(p))
                .padding([3, 7])
                .on_press(crate::shell::Message::FilterChanged(String::new()))
                .into(),
            );
        }

        let row = crate::views::wrap_row(chips)
            .spacing(5.0)
            .line_spacing(4.0);

        iced::widget::container(row)
            .padding([4, 10])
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

/// Computes the next filter string when a host quick-filter chip is clicked:
/// clicking the already-active host clears the filter; clicking another host selects it.
#[must_use]
pub(super) fn next_host_filter_query(current_filter: &str, host: &str) -> String {
    if current_filter.trim().eq_ignore_ascii_case(host.trim()) {
        String::new()
    } else {
        host.to_owned()
    }
}

fn host_filter_chip<'a>(
    p: crate::theme::KilnPalette,
    dot_color: Option<iced::Color>,
    label: &'a str,
    is_active: bool,
    msg: crate::shell::Message,
) -> iced::Element<'a, crate::shell::Message> {
    let mut inner = iced::widget::row![]
        .spacing(5)
        .align_y(iced::Alignment::Center);
    if let Some(dot) = dot_color {
        inner = inner.push(crate::theme::status_dot(dot, 6.0));
    }
    inner = inner.push(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .wrapping(iced::widget::text::Wrapping::None),
    );
    iced::widget::button(inner)
        .padding([3, 8])
        .style(move |t: &iced::Theme, s: iced::widget::button::Status| {
            if is_active {
                let mut style = crate::theme::primary_button_style(p)(t, s);
                style.border = crate::theme::square_border(crate::theme::BRAND_RED, 1.0);
                style
            } else {
                crate::theme::secondary_button_style(p)(t, s)
            }
        })
        .on_press(msg)
        .into()
}
