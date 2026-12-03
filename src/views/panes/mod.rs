//! Live Herdr Core (`hc`) panes, per-user connection selector/form, and Rio terminal view.

mod badges;
mod connect;
mod diff;
mod groups;
mod toolbar;
mod unlinked;
mod viewport;

impl crate::shell::CockpitApp {
    pub(crate) fn view_panes(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let hc_connection_bar = self.view_hc_connection_bar(p);
        let nudge_bar = self.view_pane_nudge_bar(p);
        let list_panel = self.view_panes_list_panel(p, &auth);

        let mut col = iced::widget::column![hc_connection_bar, nudge_bar, list_panel].spacing(12);
        if let Some(session) = &self.rio_session {
            col = col.push(self.view_rio_session_panel(session, &auth));
        }
        col.into()
    }

    fn view_panes_list_panel(
        &self,
        p: crate::theme::KilnPalette,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'_, crate::shell::Message> {
        let model = crate::core::build_panes_view_model(
            &self.snapshot.attempts,
            &self.snapshot.panes,
            &self.snapshot.pane_meta,
            &self.filter,
        );
        let header_right = Self::format_panes_header_right(&model);

        let mut list_rows = iced::widget::column![
            crate::views::panel_header(p, "LIVE ATTEMPTS & HERDR PANES", header_right),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        let mut section_count = 0usize;
        for group in &model.groups {
            if section_count > 0 {
                list_rows = list_rows.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            section_count += 1;
            list_rows = list_rows.push(self.view_pane_group_section(p, group, auth));
        }

        if !model.unlinked_attempts.is_empty() {
            if section_count > 0 {
                list_rows = list_rows.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            section_count += 1;
            list_rows = list_rows.push(self.view_unlinked_attempts_section(
                p,
                &model.unlinked_attempts,
                auth,
            ));
        }

        if section_count == 0 {
            list_rows = list_rows.push(
                iced::widget::container(
                    iced::widget::text("No active attempts or matching Herdr panes.")
                        .font(crate::views::FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        iced::widget::container(list_rows)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_pane_nudge_bar(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        iced::widget::container(
            iced::widget::row![
                iced::widget::text("NUDGE PROMPT")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.muted_foreground),
                iced::widget::text_input(
                    "Operator message delivered to selected attempt…",
                    &self.nudge_text,
                )
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::NudgeChanged)
                .width(iced::Length::Fill)
                .padding([7, 10])
                .size(12),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        )
        .padding([10, 14])
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
    }

    fn format_panes_header_right(model: &crate::core::PanesViewModel<'_>) -> String {
        let mut blocked_count = 0usize;
        let mut working_count = 0usize;
        let mut done_count = 0usize;
        let mut visible_pane_count = 0usize;
        for group in &model.groups {
            for item in &group.items {
                visible_pane_count += 1;
                let (label, _) = crate::core::classify_herdr_pane_badge(
                    item.meta.and_then(|m| m.agent_status.as_deref()),
                    item.meta.is_none_or(|m| m.seen),
                );
                match label {
                    "BLOCKED" => blocked_count += 1,
                    "WORKING" => working_count += 1,
                    "DONE" => done_count += 1,
                    _ => {}
                }
            }
        }
        if visible_pane_count == 0 && model.unlinked_attempts.is_empty() {
            "STEERING & CAPTURE".to_owned()
        } else {
            format!(
                "{blocked_count} BLK · {working_count} WRK · {done_count} DONE · {visible_pane_count} PANES"
            )
        }
    }
}
