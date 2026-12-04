//! Grouped Herdr pane rows and linked attempt actions.

impl crate::shell::CockpitApp {
    pub(super) fn view_pane_group_section<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        group: &crate::core::HerdrPaneGroup<'a>,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut group_path_parts = vec![group.machine.clone()];
        if !group.workspace_id.is_empty() {
            group_path_parts.push(group.workspace_id.clone());
        }
        if !group.tab_id.is_empty() {
            group_path_parts.push(group.tab_id.clone());
        }
        let group_heading = group_path_parts.join("  /  ");
        let group_count_label = if group.items.len() == 1 {
            "1 PANE".to_owned()
        } else {
            format!("{} PANES", group.items.len())
        };

        let mut col = iced::widget::column![
            iced::widget::container(
                iced::widget::row![
                    iced::widget::text(group_heading)
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(11)
                        .color(p.foreground)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .width(iced::Length::Fill),
                    iced::widget::text(group_count_label)
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center)
                .width(iced::Length::Fill),
            )
            .padding([6, 16])
            .width(iced::Length::Fill)
            .style(crate::theme::table_head_style(p)),
        ];

        for item in &group.items {
            col = col
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(self.view_linked_pane_row(p, item, auth));
        }

        col.into()
    }

    fn view_linked_pane_row<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        item: &crate::core::LinkedPaneItem<'a>,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let pane = item.pane;
        let meta = item.meta;
        let title_items = self.build_linked_pane_title_items(p, item);
        let subtitle = crate::core::format_herdr_pane_subtitle(meta, &pane.command, &pane.title);
        let subtitle_text = match item.attempt {
            Some(attempt) => format!("{}  ·  {subtitle}", attempt.repository),
            None => subtitle,
        };

        let left_col = iced::widget::column![
            crate::views::wrap_row(title_items)
                .spacing(8.0)
                .line_spacing(4.0),
            iced::widget::text(subtitle_text)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(4)
        .width(iced::Length::Fill);

        let mut action_row = iced::widget::row![left_col]
            .spacing(8)
            .align_y(iced::Alignment::Center);

        if let Some(attempt) = item.attempt {
            action_row = self.push_attempt_action_buttons(action_row, p, attempt, auth);
        }
        action_row = action_row.push(self.view_open_rio_button(p, pane));

        iced::widget::container(action_row)
            .padding([10, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_open_rio_button<'a>(
        &self,
        p: crate::theme::KilnPalette,
        pane: &crate::core::PaneRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_viewing = self
            .rio_session
            .as_ref()
            .is_some_and(|s| s.machine == pane.machine && s.pane_id == pane.pane_id);
        let is_capturing = self
            .capture_in_flight
            .as_ref()
            .is_some_and(|(m, pid)| m == &pane.machine && pid == &pane.pane_id);
        let capture_label = if is_capturing {
            "OPENING…"
        } else if is_viewing {
            "VIEWING"
        } else {
            "OPEN RIO"
        };
        let is_capture_highlighted = is_viewing || is_capturing;

        iced::widget::button(
            iced::widget::text(capture_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_capture_highlighted))
        .padding([5, 10])
        .on_press(crate::shell::Message::OpenRioPane(
            pane.machine.clone(),
            pane.pane_id.clone(),
        ))
        .into()
    }

    fn build_linked_pane_title_items<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        item: &crate::core::LinkedPaneItem<'a>,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let pane = item.pane;
        let meta = item.meta;
        let (badge_label, badge_tone) = crate::core::format_herdr_status_badge(meta);
        let primary_label = item
            .attempt
            .map(|a| a.agent_name.clone())
            .or_else(|| meta.and_then(|m| m.name.clone()))
            .or_else(|| meta.and_then(|m| m.pane_label.clone()))
            .unwrap_or_else(|| pane.pane_id.clone());

        let mut title_items: Vec<iced::Element<'a, crate::shell::Message>> = vec![
            crate::views::signal_badge(p, badge_tone, badge_label),
            iced::widget::text(primary_label.clone())
                .font(crate::views::FONT_MONO_BOLD)
                .size(13)
                .color(p.foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        ];

        if primary_label != pane.pane_id {
            title_items.push(
                iced::widget::text(&pane.pane_id)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }

        title_items.extend(self.build_linked_pane_meta_items(p, item));
        title_items
    }

    fn build_linked_pane_meta_items<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        item: &crate::core::LinkedPaneItem<'a>,
    ) -> Vec<iced::Element<'a, crate::shell::Message>> {
        let mut title_items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(5);
        if let Some(a) = item.attempt {
            title_items.push(crate::views::signal_badge(
                p,
                crate::core::classify_attempt_phase_tone(&a.phase),
                a.phase.to_uppercase(),
            ));
            title_items.push(
                iced::widget::text(format!("{}  #{}", a.kind, a.fence))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }

        if let Some(m) = item.meta {
            if let Some(unseen) = m.unseen_turns
                && unseen > 0
            {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Warning,
                    format!("+{unseen} NEW"),
                ));
            }
            if let Some(turn) = m.turn {
                title_items.push(
                    iced::widget::text(format!("T#{turn}"))
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                );
            }
            if let Some(since_ms) = m.status_ms {
                let age = crate::core::format_herdr_elapsed_age(
                    since_ms,
                    crate::client::unix_now_ms(),
                );
                title_items.push(
                    iced::widget::text(age)
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                );
            }
            if let Some(parent) = &m.parent_pane_id {
                title_items.push(
                    iced::widget::text(format!("FROM {parent}"))
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                );
            }
            if m.backend
                .as_deref()
                .is_some_and(|b| b.eq_ignore_ascii_case("rex"))
            {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    "REX".to_owned(),
                ));
            }
            if m.osc7501_reported == Some(true) {
                let label = match m.status_records_count {
                    Some(n) if n > 1 => format!("7501 · {n}"),
                    _ => "7501".to_owned(),
                };
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    label,
                ));
            }
            if let Some(resume_prog) = &m.resume_program {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Success,
                    format!("RESUME {resume_prog}"),
                ));
            }
            for port in m.listening_ports.iter().take(4) {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Queued,
                    format!(":{port}"),
                ));
            }
            if m.focused {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Info,
                    "FOCUSED".to_owned(),
                ));
            }
            if let Some(scroll) = &m.scroll
                && scroll.offset_from_bottom > 0
            {
                title_items.push(crate::views::signal_badge(
                    p,
                    crate::theme::SignalTone::Queued,
                    format!("UP:{}", scroll.offset_from_bottom),
                ));
            }
        }

        let other_viewers = crate::core::viewers_for_pane(
            &self.snapshot.presence,
            &item.pane.machine,
            &item.pane.pane_id,
            self.snapshot.whoami.as_ref(),
        );
        if let Some(viewing_label) = crate::core::format_viewing_indicator(&other_viewers) {
            title_items.push(
                iced::widget::text(viewing_label)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.info)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            );
        }
        title_items
    }
}
