//! Left navigation sidebar, brand mark, and module count list.

fn active_indicator_style(is_active: bool) -> iced::widget::container::Style {
    iced::widget::container::Style {
        text_color: None,
        background: Some(iced::Background::Color(if is_active {
            crate::theme::BRAND_RED
        } else {
            iced::Color::TRANSPARENT
        })),
        border: iced::Border {
            color: iced::Color::TRANSPARENT,
            width: 0.0,
            radius: iced::border::Radius {
                top_left: 0.0,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
        },
        shadow: iced::Shadow {
            color: iced::Color::TRANSPARENT,
            offset: iced::Vector::new(0.0, 0.0),
            blur_radius: 0.0,
        },
    }
}

impl crate::shell::CockpitApp {
    pub(crate) fn render_sidebar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let active_attempts = crate::core::active_attempt_count(&self.snapshot.attempts);
        let is_firing =
            active_attempts > 0 || self.snapshot.dispatch_state.eq_ignore_ascii_case("running");

        let brand = iced::widget::row![
            crate::theme::brand_mark(is_firing, 32.0),
            iced::widget::column![
                iced::widget::text("KILN")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(16)
                    .color(crate::theme::SIDEBAR_FG),
                iced::widget::text("STEERING COCKPIT")
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(crate::theme::SIDEBAR_MUTED),
            ]
            .spacing(1),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);

        let nav = self.render_sidebar_nav(active_attempts);
        let controls = self.render_sidebar_controls(p);

        let nav_scroll = iced::widget::scrollable(nav.width(iced::Length::Fill))
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::new()
                    .width(4)
                    .scroller_width(4)
                    .spacing(2),
            ))
            .style(crate::theme::sidebar_scrollable_style())
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);

        let body = iced::widget::column![
            brand,
            iced::widget::horizontal_rule(1).style(crate::theme::sidebar_rule_style()),
            nav_scroll,
            iced::widget::horizontal_rule(1).style(crate::theme::sidebar_rule_style()),
            controls,
        ]
        .spacing(12)
        .padding([16, 12])
        .width(iced::Length::Fixed(240.0))
        .height(iced::Length::Fill);

        iced::widget::container(body)
            .width(iced::Length::Fixed(240.0))
            .height(iced::Length::Fill)
            .style(crate::theme::sidebar_style())
            .into()
    }

    fn render_sidebar_nav(
        &self,
        active_attempts: usize,
    ) -> iced::widget::Column<'_, crate::shell::Message> {
        let mut nav = iced::widget::column![
            iced::widget::text("VIEWS")
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(crate::theme::SIDEBAR_MUTED),
        ]
        .spacing(4);

        for (idx, &tab) in self.modules.enabled_tabs().iter().enumerate() {
            nav = nav.push(self.render_sidebar_nav_item(idx, tab, active_attempts));
        }
        nav
    }

    fn render_sidebar_nav_item(
        &self,
        idx: usize,
        tab: crate::core::CockpitTab,
        active_attempts: usize,
    ) -> iced::Element<'_, crate::shell::Message> {
        let label = crate::core::module_spec(tab).label;
        let is_active = self.tab == tab;
        let count = self.sidebar_tab_count(tab, active_attempts);

        let indicator = iced::widget::container(iced::widget::Space::new(
            iced::Length::Fixed(3.0),
            iced::Length::Fixed(24.0),
        ))
        .style(move |_theme: &iced::Theme| active_indicator_style(is_active));

        let label_row = iced::widget::row![
            iced::widget::text(format!("0{}", idx + 1))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(if is_active {
                    crate::theme::BRAND_RED
                } else {
                    crate::theme::SIDEBAR_MUTED
                })
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text(label.to_uppercase())
                .font(if is_active {
                    crate::views::FONT_MONO_BOLD
                } else {
                    crate::views::FONT_MONO
                })
                .size(11)
                .color(if is_active {
                    crate::theme::SIDEBAR_FG
                } else {
                    crate::theme::SIDEBAR_MUTED
                })
                .wrapping(iced::widget::text::Wrapping::None)
                .width(iced::Length::Fill),
            iced::widget::text(count)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(if is_active {
                    crate::theme::SIDEBAR_FG
                } else {
                    crate::theme::SIDEBAR_MUTED
                })
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);

        let item_btn = iced::widget::button(label_row)
            .style(crate::theme::sidebar_nav_button_style(is_active))
            .padding([7, 8])
            .width(iced::Length::Fill)
            .on_press(crate::shell::Message::SelectTab(tab));

        iced::widget::row![indicator, item_btn]
            .align_y(iced::Alignment::Center)
            .into()
    }

    fn sidebar_tab_count(&self, tab: crate::core::CockpitTab, active_attempts: usize) -> String {
        match tab {
            crate::core::CockpitTab::Machines => format!("{}", self.snapshot.machines.len()),
            crate::core::CockpitTab::Claims => {
                if self.snapshot.tokens.is_empty() {
                    format!("{}", self.snapshot.claims.len())
                } else {
                    format!(
                        "{}/{}",
                        self.snapshot.claims.len(),
                        self.snapshot.tokens.len()
                    )
                }
            }
            crate::core::CockpitTab::Work => {
                if self.snapshot.approvals.is_empty() {
                    format!("{}", self.snapshot.work.len())
                } else {
                    format!(
                        "{}/{}",
                        self.snapshot.work.len(),
                        self.snapshot.approvals.len()
                    )
                }
            }
            crate::core::CockpitTab::MergeQueue => {
                crate::core::format_merge_queue_sidebar_badge(self.snapshot.merge_train.as_ref())
            }
            crate::core::CockpitTab::Panes => {
                format!("{active_attempts}/{}", self.snapshot.panes.len())
            }
            crate::core::CockpitTab::Cairn => {
                let counts = crate::core::summarize_cairn_stages(&self.snapshot.cairn_changes);
                format!("{}", counts.total_active)
            }
            crate::core::CockpitTab::Editor => {
                format!("{}", self.graph_editor.graph().node_count())
            }
            crate::core::CockpitTab::Egglog => "EGG".to_owned(),
        }
    }
}
