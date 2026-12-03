//! Bottom-center Factorio/Mindustry docked 1-9 hotbar in pitch-black NASA-1975 ink.

impl crate::shell::CockpitApp {
    pub(super) fn render_factory_hotbar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let enabled = self.modules.enabled_tabs();
        let active_attempts = crate::core::active_attempt_count(&self.snapshot.attempts);
        let inbox_count = crate::core::upgrade::build_inbox_items(&self.snapshot).len();

        let mut slots: Vec<iced::Element<'_, crate::shell::Message>> =
            Vec::with_capacity(enabled.len() + 2);
        for (idx, &tab) in enabled.iter().take(9).enumerate() {
            let spec = crate::core::module_spec(tab);
            let is_active = self.tab == tab;
            let count = self.hotbar_badge(tab, active_attempts, inbox_count);

            let slot_body = iced::widget::row![
                iced::widget::text(format!("{}", idx + 1))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(if is_active {
                        crate::theme::BRAND_RED
                    } else {
                        crate::theme::SIDEBAR_MUTED
                    })
                    .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::text(spec.short_label)
                    .font(if is_active {
                        crate::views::FONT_MONO_BOLD
                    } else {
                        crate::views::FONT_MONO
                    })
                    .size(10)
                    .color(if is_active {
                        crate::theme::SIDEBAR_FG
                    } else {
                        crate::theme::SIDEBAR_MUTED
                    })
                    .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::text(count)
                    .font(crate::views::FONT_MONO)
                    .size(9)
                    .color(if tab == crate::core::CockpitTab::Inbox && inbox_count > 0 {
                        crate::theme::BRAND_RED
                    } else {
                        crate::theme::SIDEBAR_MUTED
                    })
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(5)
            .padding([6, 9])
            .align_y(iced::Alignment::Center);

            slots.push(
                iced::widget::button(slot_body)
                    .padding(0)
                    .style(move |_t: &iced::Theme, status: iced::widget::button::Status| {
                        let mut style = crate::theme::sidebar_nav_button_style(is_active)(_t, status);
                        if is_active {
                            style.border = crate::theme::square_border(crate::theme::BRAND_RED, 1.0);
                        }
                        style
                    })
                    .on_press(crate::shell::Message::SelectTab(tab))
                    .into(),
            );
        }

        let anim_label = if self.hud.factory_anim_enabled {
            "LIVE 60FPS"
        } else {
            "STATIC"
        };
        slots.push(
            iced::widget::button(
                iced::widget::text(anim_label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([6, 8])
            .style(crate::theme::sidebar_control_button_style())
            .on_press(crate::shell::Message::Ui(
                crate::shell::UiMsg::FactoryToggleAnim,
            ))
            .into(),
        );
        slots.push(
            iced::widget::button(
                iced::widget::text("?")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([6, 8])
            .style(crate::theme::sidebar_control_button_style())
            .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::ToggleHelp))
            .into(),
        );

        let bar = crate::views::wrap_row(slots).spacing(4.0).line_spacing(4.0);
        let dock = iced::widget::container(bar)
            .padding([3, 6])
            .width(iced::Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .style(move |_t: &iced::Theme| iced::widget::container::Style {
                text_color: Some(crate::theme::SIDEBAR_FG),
                background: Some(iced::Background::Color(crate::theme::SIDEBAR_BG)),
                border: crate::theme::square_border(p.frame, 0.0),
                shadow: crate::theme::no_shadow(),
            });

        dock.into()
    }

    fn hotbar_badge(
        &self,
        tab: crate::core::CockpitTab,
        active_attempts: usize,
        inbox_count: usize,
    ) -> String {
        match tab {
            crate::core::CockpitTab::Factory => "MAP".to_owned(),
            crate::core::CockpitTab::Inbox => format!("{inbox_count}"),
            crate::core::CockpitTab::Machines => format!("{}", self.snapshot.machines.len()),
            crate::core::CockpitTab::Claims => format!("{}", self.snapshot.claims.len()),
            crate::core::CockpitTab::Work => format!("{}", self.snapshot.work.len()),
            crate::core::CockpitTab::MergeQueue => {
                crate::core::format_merge_queue_sidebar_badge(self.snapshot.merge_train.as_ref())
            }
            crate::core::CockpitTab::Panes => {
                format!("{active_attempts}/{}", self.snapshot.panes.len())
            }
            crate::core::CockpitTab::Cairn => {
                let c = crate::core::summarize_cairn_stages(&self.snapshot.cairn_changes);
                format!("{}", c.total_active)
            }
            crate::core::CockpitTab::Editor => {
                format!("{}", self.graph_editor.graph().node_count())
            }
            crate::core::CockpitTab::Egglog => "EGG".to_owned(),
        }
    }
}
