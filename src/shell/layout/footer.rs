//! Rail footer: control link, two-segment endpoint switch, sync/theme buttons, debug HUD.

/// Sidebar segment / toggle look: inverted ink when active, hairline outline otherwise.
fn segment_style(
    is_active: bool,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_theme, status| {
        let is_hovered = matches!(
            status,
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
        );
        let (background, text_color) = if is_active {
            (Some(iced::Background::Color(crate::theme::SIDEBAR_FG)), iced::Color::BLACK)
        } else if is_hovered {
            (None, crate::theme::SIDEBAR_FG)
        } else {
            (None, crate::theme::SIDEBAR_MUTED)
        };
        iced::widget::button::Style {
            background,
            text_color,
            border: iced::Border {
                color: if is_active || is_hovered {
                    crate::theme::SIDEBAR_FG
                } else {
                    crate::theme::SIDEBAR_MUTED
                },
                width: 1.0,
                radius: iced::border::Radius::from(0.0),
            },
            shadow: crate::theme::no_shadow(),
        }
    }
}

fn caption<'a>(value: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(value)
        .font(crate::views::FONT_MONO)
        .size(9)
        .color(crate::theme::SIDEBAR_MUTED)
        .wrapping(iced::widget::text::Wrapping::None)
}

fn control_button<'a>(
    label: &'a str,
    message: crate::shell::Message,
) -> iced::widget::Button<'a, crate::shell::Message> {
    iced::widget::button(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO)
            .size(10)
            .width(iced::Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::sidebar_control_button_style())
    .padding([6, 8])
    .on_press(message)
}

/// One `LOCAL` / `REMOTE` segment; the active segment is inert.
fn endpoint_segment<'a>(
    label: &'a str,
    url: &str,
    is_active: bool,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::button(
        iced::widget::text(label)
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(segment_style(is_active))
    .padding([3, 6])
    .on_press_maybe((!is_active).then(|| crate::shell::Message::SwitchEndpoint(url.to_owned())))
    .into()
}

impl crate::shell::CockpitApp {
    pub(crate) fn render_sidebar_controls(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let has_bearer_token = crate::client::has_bearer_token();
        if self.hud.rail_compact {
            return self.render_compact_controls(p, has_bearer_token);
        }
        let link_row = iced::widget::row![
            iced::widget::text(crate::core::format_endpoint_label(&self.url))
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(crate::theme::SIDEBAR_FG)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::horizontal_space(),
            iced::widget::text(if has_bearer_token { "BEARER" } else { "PEER" })
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(if has_bearer_token {
                    p.success
                } else {
                    crate::theme::SIDEBAR_MUTED
                }),
        ]
        .align_y(iced::Alignment::Center);
        let is_local = self.url == crate::core::DEFAULT_LOCAL_URL;
        let is_remote = self.url == crate::core::DEFAULT_REMOTE_URL;
        let endpoint_row = iced::widget::row![
            caption("ENDPOINT"),
            iced::widget::horizontal_space(),
            endpoint_segment("LOCAL", crate::core::DEFAULT_LOCAL_URL, is_local),
            endpoint_segment("REMOTE", crate::core::DEFAULT_REMOTE_URL, is_remote),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);

        let mut col = iced::widget::column![
            caption("CONTROL LINK"),
            link_row,
            endpoint_row,
            self.render_sidebar_action_row(),
        ]
        .spacing(6);
        if self.hud.debug_hud {
            col = col.push(self.render_sidebar_cadence(p));
        }
        col.push(self.render_sidebar_hint()).into()
    }

    fn render_sidebar_action_row(&self) -> iced::Element<'_, crate::shell::Message> {
        iced::widget::row![
            control_button(
                if self.loading { "SYNC…" } else { "SYNC" },
                crate::shell::Message::RefreshNow,
            )
            .width(iced::Length::FillPortion(1)),
            control_button(
                if self.dark_mode { "PAPER" } else { "DARK" },
                crate::shell::Message::ToggleTheme,
            )
            .width(iced::Length::FillPortion(1)),
        ]
        .spacing(6)
        .into()
    }

    /// Keyboard hint line plus the subtle `DBG` debug-HUD toggle.
    fn render_sidebar_hint(&self) -> iced::Element<'_, crate::shell::Message> {
        let hints = iced::widget::column![caption(crate::views::chrome::shortcut_hint())]
            .spacing(2)
            .width(iced::Length::Fill);
        #[cfg(not(target_arch = "wasm32"))]
        let hints = hints.push(caption(format!(
            "CTRL+1..{} · CTRL+TAB",
            self.modules.enabled_tabs().len()
        )));
        let debug_btn = iced::widget::button(
            iced::widget::text("DBG")
                .font(crate::views::FONT_MONO)
                .size(9)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(segment_style(self.hud.debug_hud))
        .padding([3, 6])
        .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::ToggleDebug));
        iced::widget::row![hints, debug_btn]
            .spacing(6)
            .align_y(iced::Alignment::End)
            .into()
    }

    /// Debug-only render cadence and raw coordinator endpoint.
    fn render_sidebar_cadence(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let is_animating = self.gauges.is_animating();
        let cadence = if is_animating {
            format!("{:.0} FPS", self.fps_estimate.round())
        } else {
            "IDLE 0%".to_owned()
        };
        iced::widget::column![
            iced::widget::row![
                caption("RENDER"),
                iced::widget::horizontal_space(),
                iced::widget::text(cadence)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(if is_animating {
                        p.success
                    } else {
                        crate::theme::SIDEBAR_MUTED
                    }),
            ],
            caption(format!("API {}", self.url)),
        ]
        .spacing(4)
        .into()
    }

    /// Minimal 56px footer: link pip, `SYNC`, and `DK`/`PP` theme toggle.
    fn render_compact_controls(
        &self,
        p: crate::theme::KilnPalette,
        has_bearer_token: bool,
    ) -> iced::Element<'_, crate::shell::Message> {
        let link_color = if has_bearer_token {
            p.success
        } else {
            crate::theme::SIDEBAR_MUTED
        };
        iced::widget::column![
            crate::theme::status_dot(link_color, 6.0),
            control_button(
                if self.loading { "…" } else { "SYNC" },
                crate::shell::Message::RefreshNow,
            )
            .padding([5, 2])
            .width(iced::Length::Fill),
            control_button(
                if self.dark_mode { "PP" } else { "DK" },
                crate::shell::Message::ToggleTheme,
            )
            .padding([5, 2])
            .width(iced::Length::Fill),
        ]
        .spacing(6)
        .align_x(iced::Alignment::Center)
        .width(iced::Length::Fill)
        .into()
    }
}
