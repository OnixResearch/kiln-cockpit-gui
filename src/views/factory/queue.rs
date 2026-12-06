//! Left column of the Tactical Command Deck: Actionable Inbox/Blockers + Work & Merge Control.

impl crate::shell::CockpitApp {
    pub(super) fn render_inbox_pane(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let items = crate::core::upgrade::build_inbox_items(&self.snapshot);
        let right = super::nav_link_btn(p, "FULL INBOX ->", crate::core::CockpitTab::Inbox);
        let header = super::pane_header(p, "INBOX & BLOCKERS", format!("{}", items.len()), right);

        let mut list = iced::widget::column![].spacing(0).width(iced::Length::Fill);
        let mut shown = 0usize;
        for item in &items {
            if !self.filter.trim().is_empty()
                && !crate::core::matches_filter(&self.filter, &item.title)
                && !crate::core::matches_filter(&self.filter, &item.detail)
                && !crate::core::matches_filter(&self.filter, &item.id)
            {
                continue;
            }
            if shown > 0 {
                list = list.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            shown += 1;
            let is_selected = matches!(
                &self.hud.deck_focus,
                Some(crate::core::factory::DeckFocus::Inbox(id)) if id == &item.id
            );
            list = list.push(render_inbox_row(p, item, is_selected));
        }
        if shown == 0 {
            list = list.push(
                iced::widget::container(
                    iced::widget::text("ALL CLEAR — 0 pending decisions, approvals, or finalizers.")
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.success),
                )
                .padding([8, 10]),
            );
        }

        if shown <= super::INBOX_COMPACT_MAX_ITEMS {
            super::pane_shell_shrink(p, header, list.into())
        } else {
            super::pane_shell(p, header, list.into())
        }
    }

    pub(super) fn visible_inbox_count(&self) -> usize {
        crate::core::upgrade::build_inbox_items(&self.snapshot)
            .into_iter()
            .filter(|item| {
                self.filter.trim().is_empty()
                    || crate::core::matches_filter(&self.filter, &item.title)
                    || crate::core::matches_filter(&self.filter, &item.detail)
                    || crate::core::matches_filter(&self.filter, &item.id)
            })
            .count()
    }

    pub(super) fn render_work_merge_pane(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let filtered = crate::core::factory::filter_deck_work(
            &self.snapshot,
            self.hud.deck_work_filter,
            &self.filter,
        );
        let mq_badge =
            crate::core::format_merge_queue_sidebar_badge(self.snapshot.merge_train.as_ref());

        let right = iced::widget::row![
            iced::widget::button(
                iced::widget::text(format!("MQ {mq_badge}"))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([4, 7])
            .on_press(crate::shell::Message::SelectTab(
                crate::core::CockpitTab::MergeQueue,
            )),
            super::nav_link_btn(p, "ALL WORK ->", crate::core::CockpitTab::Work),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .into();

        let header = super::pane_header(
            p,
            "WORK & MERGE CONTROL",
            format!("{}/{}", filtered.len(), self.snapshot.work.len()),
            right,
        );

        let pills = render_work_filter_pills(p, self.hud.deck_work_filter, &self.hud.deck_summary);
        let mut body = iced::widget::column![
            iced::widget::container(pills)
                .padding([4, 8])
                .width(iced::Length::Fill)
                .style(crate::theme::table_head_style(p)),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ]
        .width(iced::Length::Fill);

        for (idx, row) in filtered.iter().enumerate() {
            if idx > 0 {
                body = body.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            let key = crate::core::work_meta_key(&row.repository, &row.title);
            let is_running = !row.blocked
                && self
                    .snapshot
                    .work_meta
                    .get(&key)
                    .is_some_and(|m| m.attempt_count > 0);
            let is_selected = matches!(
                &self.hud.deck_focus,
                Some(crate::core::factory::DeckFocus::Work(k)) if k == &key
            );
            body = body.push(render_work_row(p, row, key, (is_running, is_selected)));
        }

        if filtered.is_empty() {
            body = body.push(
                iced::widget::container(
                    iced::widget::text("No work items match the active filter.")
                        .font(crate::views::FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                )
                .padding([10, 10]),
            );
        }

        super::pane_shell(p, header, body.into())
    }
}

fn render_inbox_row<'a>(
    p: crate::theme::KilnPalette,
    item: &crate::core::upgrade::InboxItem,
    is_selected: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let (tag, tone) = match item.kind {
        crate::core::upgrade::InboxItemKind::OpenDecision => {
            ("DECISION", crate::theme::SignalTone::Danger)
        }
        crate::core::upgrade::InboxItemKind::BlockedPane => {
            ("AGENT", crate::theme::SignalTone::Danger)
        }
        crate::core::upgrade::InboxItemKind::PendingApproval => {
            ("APPROVAL", crate::theme::SignalTone::Warning)
        }
        crate::core::upgrade::InboxItemKind::StuckFinalizer => {
            ("FINALIZER", crate::theme::SignalTone::Danger)
        }
        crate::core::upgrade::InboxItemKind::BlockedAttempt => {
            ("BLOCKED", crate::theme::SignalTone::Warning)
        }
    };
    let row_content = iced::widget::column![
        iced::widget::row![
            crate::views::signal_badge(p, tone, tag.to_owned()),
            iced::widget::text(item.title.clone())
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(if is_selected { crate::theme::BRAND_RED } else { p.foreground })
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .width(iced::Length::Fill),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
        iced::widget::text(item.detail.clone())
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(2)
    .width(iced::Length::Fill);

    iced::widget::button(row_content)
        .padding([6, 10])
        .width(iced::Length::Fill)
        .style(super::row_btn_style(p, is_selected))
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::DeckSelect(crate::core::factory::DeckFocus::Inbox(
                item.id.clone(),
            )),
        ))
        .into()
}

fn render_work_filter_pills<'a>(
    p: crate::theme::KilnPalette,
    active: crate::core::factory::DeckWorkFilter,
    sum: &crate::core::factory::DeckSummary,
) -> iced::Element<'a, crate::shell::Message> {
    let defs = [
        (crate::core::factory::DeckWorkFilter::All, format!("ALL {}", sum.total_work)),
        (crate::core::factory::DeckWorkFilter::Blocked, format!("BLOCKED {}", sum.blocked_work)),
        (crate::core::factory::DeckWorkFilter::Queued, "QUEUED".to_owned()),
        (crate::core::factory::DeckWorkFilter::Running, "RUNNING".to_owned()),
    ];
    let mut pills: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(defs.len());
    for (mode, label) in defs {
        let is_active = active == mode;
        pills.push(
            iced::widget::button(
                iced::widget::text(label)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(9)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([4, 7])
            .style(move |t: &iced::Theme, s: iced::widget::button::Status| {
                if is_active {
                    crate::theme::primary_button_style(p)(t, s)
                } else {
                    crate::theme::secondary_button_style(p)(t, s)
                }
            })
            .on_press(crate::shell::Message::Ui(
                crate::shell::UiMsg::DeckSetWorkFilter(mode),
            ))
            .into(),
        );
    }
    crate::views::wrap_row(pills).spacing(4.0).line_spacing(4.0).into()
}

fn render_work_row<'a>(
    p: crate::theme::KilnPalette,
    row: &'a crate::core::WorkRow,
    key: String,
    flags: (bool, bool),
) -> iced::Element<'a, crate::shell::Message> {
    let (is_running, is_selected) = flags;
    let (tone, badge) = if row.blocked {
        (crate::theme::SignalTone::Danger, "BLOCKED")
    } else if is_running {
        (crate::theme::SignalTone::Info, "RUNNING")
    } else {
        (crate::theme::SignalTone::Success, "QUEUED")
    };
    let repo_short = row
        .repository
        .rsplit_once('/')
        .map_or(row.repository.as_str(), |(_, name)| name);

    let content = iced::widget::column![
        iced::widget::row![
            iced::widget::text(format!("P{}", row.priority))
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::text(repo_short)
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .color(p.info)
                .wrapping(iced::widget::text::Wrapping::None),
            iced::widget::horizontal_space(),
            crate::views::signal_badge(p, tone, badge.to_owned()),
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center),
        iced::widget::text(&row.title)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(if is_selected { crate::theme::BRAND_RED } else { p.foreground })
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(2)
    .width(iced::Length::Fill);

    iced::widget::button(content)
        .padding([5, 10])
        .width(iced::Length::Fill)
        .style(super::row_btn_style(p, is_selected))
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::DeckSelect(crate::core::factory::DeckFocus::Work(key)),
        ))
        .into()
}
