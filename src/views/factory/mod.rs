//! Zero-waste multi-pane Tactical Command Deck (`01 COMMAND`).
//!
//! Surfaces live hosts (with 60s sparklines), actionable inbox/blockers, live agent
//! panes, work & merge control, open claims & live event feed, and an always-live
//! right-hand Action Deck on a single zero-scroll screen.

mod fleet;
mod hosts;
mod hotbar;
mod inspect;
mod queue;
mod topbar;

impl crate::shell::CockpitApp {
    /// Full-bleed dense multi-pane Command Deck framed by pitch-black 1-9 bar, telemetry ribbon, and host strip.
    pub(crate) fn render_factory_hud(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let mut frame = iced::widget::column![
            self.render_deck_hotbar(p),
            self.render_deck_topbar(p),
        ]
        .spacing(0)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill);

        if let Some(tray) = self.render_banner_tray(p) {
            frame = frame.push(tray);
        }

        frame = frame.push(self.render_host_strip(p));

        let grid = iced::widget::container(self.build_responsive_grid(p))
            .padding([6, 8])
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);

        frame = frame.push(grid);

        iced::widget::container(frame)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(move |_t: &iced::Theme| iced::widget::container::Style {
                text_color: Some(p.foreground),
                background: Some(iced::Background::Color(p.background)),
                border: crate::theme::square_border(iced::Color::TRANSPARENT, 0.0),
                shadow: crate::theme::no_shadow(),
            })
            .into()
    }

    fn build_responsive_grid(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let narrow = iced::widget::scrollable(
            iced::widget::column![
                fixed_pane(self.render_active_agents_pane(p), 250.0),
                fixed_pane(self.render_inbox_pane(p), 210.0),
                fixed_pane(self.render_action_deck(p), 260.0),
                fixed_pane(self.render_panes_pane(p), 250.0),
                fixed_pane(self.render_work_merge_pane(p), 260.0),
                fixed_pane(self.render_claims_feed_pane(p), 290.0),
            ]
            .spacing(6)
            .width(iced::Length::Fill),
        )
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(crate::theme::scrollable_style(p));

        let medium = iced::widget::row![
            iced::widget::scrollable(
                iced::widget::column![
                    fixed_pane(self.render_active_agents_pane(p), 240.0),
                    fixed_pane(self.render_inbox_pane(p), 200.0),
                    fixed_pane(self.render_panes_pane(p), 250.0),
                    fixed_pane(self.render_work_merge_pane(p), 270.0),
                ]
                .spacing(6)
                .width(iced::Length::Fill),
            )
            .width(iced::Length::FillPortion(5))
            .height(iced::Length::Fill)
            .style(crate::theme::scrollable_style(p)),
            iced::widget::scrollable(
                iced::widget::column![
                    fixed_pane(self.render_action_deck(p), 310.0),
                    fixed_pane(self.render_claims_feed_pane(p), 340.0),
                ]
                .spacing(6)
                .width(iced::Length::Fill),
            )
            .width(iced::Length::FillPortion(4))
            .height(iced::Length::Fill)
            .style(crate::theme::scrollable_style(p)),
        ]
        .spacing(6)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill);

        let wide = self.build_wide_grid(p);
        crate::views::width_switch([narrow.into(), medium.into(), wide], (960.0, 1220.0)).into()
    }

    fn build_wide_grid(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        iced::widget::row![
            iced::widget::column![
                iced::widget::container(self.render_inbox_pane(p))
                    .width(iced::Length::Fill)
                    .height(iced::Length::FillPortion(4)),
                iced::widget::container(self.render_work_merge_pane(p))
                    .width(iced::Length::Fill)
                    .height(iced::Length::FillPortion(6)),
            ]
            .spacing(6)
            .width(iced::Length::FillPortion(4))
            .height(iced::Length::Fill),
            iced::widget::column![
                iced::widget::container(self.render_active_agents_pane(p))
                    .width(iced::Length::Fill)
                    .height(iced::Length::FillPortion(4)),
                iced::widget::container(self.render_panes_pane(p))
                    .width(iced::Length::Fill)
                    .height(iced::Length::FillPortion(3)),
                iced::widget::container(self.render_claims_feed_pane(p))
                    .width(iced::Length::Fill)
                    .height(iced::Length::FillPortion(4)),
            ]
            .spacing(6)
            .width(iced::Length::FillPortion(4))
            .height(iced::Length::Fill),
            iced::widget::container(self.render_action_deck(p))
                .width(iced::Length::FillPortion(3))
                .height(iced::Length::Fill),
        ]
        .spacing(6)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .into()
    }
}

fn fixed_pane<'a>(
    inner: iced::Element<'a, crate::shell::Message>,
    h: f32,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(inner)
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(h))
        .into()
}

pub(super) fn pane_shell<'a>(
    p: crate::theme::KilnPalette,
    header: iced::Element<'a, crate::shell::Message>,
    body: iced::Element<'a, crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    let scroller = iced::widget::scrollable(body)
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(5)
                .scroller_width(5),
        ))
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .style(crate::theme::scrollable_style(p));

    iced::widget::container(
        iced::widget::column![
            header,
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            scroller,
        ]
        .width(iced::Length::Fill)
        .height(iced::Length::Fill),
    )
    .clip(true)
    .width(iced::Length::Fill)
    .height(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}

pub(super) fn pane_header<'a>(
    p: crate::theme::KilnPalette,
    title: &'static str,
    count_label: String,
    right: iced::Element<'a, crate::shell::Message>,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        crate::views::wrap_row(vec![
            iced::widget::row![
                iced::widget::text(title)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                iced::widget::text(count_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .into(),
            right,
        ])
        .spacing(6.0)
        .line_spacing(4.0)
        .justify_between(true),
    )
    .padding([4, 10])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}

pub(super) fn nav_link_btn<'a>(
    p: crate::theme::KilnPalette,
    label: &'static str,
    tab: crate::core::CockpitTab,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::button(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::ghost_button_style(p))
    .padding([4, 7])
    .on_press(crate::shell::Message::SelectTab(tab))
    .into()
}

pub(super) fn row_btn_style(
    p: crate::theme::KilnPalette,
    is_selected: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |t: &iced::Theme, s: iced::widget::button::Status| {
        if is_selected {
            crate::theme::secondary_button_style(p)(t, s)
        } else {
            crate::theme::ghost_button_style(p)(t, s)
        }
    }
}

pub(super) fn empty_label<'a>(
    p: crate::theme::KilnPalette,
    msg: &'static str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text(msg)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
    )
    .padding([10, 10])
    .into()
}
