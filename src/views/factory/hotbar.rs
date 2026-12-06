//! Bottom pitch-black 1-9 docked hotbar using cached O(1) fleet counts.

/// Count live Herdr panes currently classified as `WORKING`.
#[must_use]
pub(super) fn working_herdr_pane_count(
    panes: &[crate::core::PaneRow],
    pane_meta: &std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
) -> usize {
    panes
        .iter()
        .filter(|pane| {
            let key = crate::core::pane_meta_key(&pane.machine, &pane.pane_id);
            let meta = pane_meta.get(&key);
            let (label, _) = crate::core::classify_herdr_pane_badge(
                meta.and_then(|m| m.agent_status.as_deref()),
                meta.is_none_or(|m| m.seen),
            );
            label == "WORKING"
        })
        .count()
}

/// Effective live active count matching `shell/layout/strip.rs`:
/// `max(active_attempts, working_herdr_panes)`.
#[must_use]
pub(super) fn live_active_pane_count(
    active_attempts: usize,
    panes: &[crate::core::PaneRow],
    pane_meta: &std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
) -> usize {
    active_attempts.max(working_herdr_pane_count(panes, pane_meta))
}

impl crate::shell::CockpitApp {
    pub(super) fn render_deck_hotbar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let enabled = self.modules.enabled_tabs();
        let sum = &self.hud.deck_summary;
        let mut slots: Vec<iced::Element<'_, crate::shell::Message>> =
            Vec::with_capacity(enabled.len() + 2);

        for (idx, &tab) in enabled.iter().take(9).enumerate() {
            let spec = crate::core::module_spec(tab);
            let is_active = self.tab == tab;
            let count = self.hotbar_count_label(tab, sum);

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
                    .color(if tab == crate::core::CockpitTab::Inbox && sum.inbox_count > 0 {
                        crate::theme::BRAND_RED
                    } else {
                        crate::theme::SIDEBAR_MUTED
                    })
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(5)
            .padding([5, 8])
            .align_y(iced::Alignment::Center);

            slots.push(
                iced::widget::button(slot_body)
                    .padding(0)
                    .style(move |t: &iced::Theme, status: iced::widget::button::Status| {
                        let mut style = crate::theme::sidebar_nav_button_style(is_active)(t, status);
                        if is_active {
                            style.border =
                                crate::theme::square_border(crate::theme::BRAND_RED, 1.0);
                        }
                        style
                    })
                    .on_press(crate::shell::Message::SelectTab(tab))
                    .into(),
            );
        }

        slots.push(
            iced::widget::button(
                iced::widget::text("SYNC [R]")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([5, 8])
            .style(crate::theme::sidebar_control_button_style())
            .on_press(crate::shell::Message::RefreshNow)
            .into(),
        );
        slots.push(
            iced::widget::button(
                iced::widget::text("?")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([5, 8])
            .style(crate::theme::sidebar_control_button_style())
            .on_press(crate::shell::Message::Ui(crate::shell::UiMsg::ToggleHelp))
            .into(),
        );

        let bar = crate::views::wrap_row(slots).spacing(4.0).line_spacing(4.0);
        let _ = p;
        iced::widget::container(bar)
            .padding([3, 6])
            .width(iced::Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .style(|_t: &iced::Theme| iced::widget::container::Style {
                text_color: Some(crate::theme::SIDEBAR_FG),
                background: Some(iced::Background::Color(crate::theme::SIDEBAR_BG)),
                border: crate::theme::square_border(crate::theme::SIDEBAR_MUTED, 1.0),
                shadow: crate::theme::no_shadow(),
            })
            .into()
    }

    fn hotbar_count_label(
        &self,
        tab: crate::core::CockpitTab,
        sum: &crate::core::factory::DeckSummary,
    ) -> String {
        match tab {
            crate::core::CockpitTab::Factory => "DECK".to_owned(),
            crate::core::CockpitTab::Machines => format!("{}", sum.total_hosts),
            crate::core::CockpitTab::Inbox => format!("{}", sum.inbox_count),
            crate::core::CockpitTab::Claims => format!("{}", sum.active_claims),
            crate::core::CockpitTab::Work => format!("{}", sum.total_work),
            crate::core::CockpitTab::MergeQueue => {
                crate::core::format_merge_queue_sidebar_badge(self.snapshot.merge_train.as_ref())
            }
            crate::core::CockpitTab::Panes => {
                let live_active = live_active_pane_count(
                    sum.active_attempts,
                    &self.snapshot.panes,
                    &self.snapshot.pane_meta,
                );
                format!("{live_active}/{}", sum.live_panes)
            }
            crate::core::CockpitTab::Cairn => format!("{}", sum.cairn_active),
            crate::core::CockpitTab::Editor => {
                format!("{}", self.graph_editor.graph().node_count())
            }
            crate::core::CockpitTab::Egglog => "EQ".to_owned(),
        }
    }
}
