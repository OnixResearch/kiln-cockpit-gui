//! Live Herdr Core (`hc`) panes, per-user connection selector/form, and Rio terminal view.

mod badges;
mod connect;
mod diff;
mod groups;
mod toolbar;
mod unlinked;
mod viewport;

/// Width threshold at which `07 LIVE PANES` switches to a 2-column master-detail deck.
const PANES_SPLIT_MIN_WIDTH: f32 = 1080.0;
/// Bounded scroll height for the master pane list.
const PANES_MASTER_MAX_HEIGHT: f32 = 640.0;
/// Maximum number of quick-select active panes surfaced in the empty observation deck.
const QUICK_INSPECT_LIMIT: usize = 5;

/// One quick-select target surfaced in the standby observation deck.
#[derive(Clone, Debug, Eq, PartialEq)]
struct QuickInspectTarget {
    machine: String,
    pane_id: String,
    label: String,
    status_label: &'static str,
    tone: crate::theme::SignalTone,
}

/// Collect up to `limit` panes for quick inspection, prioritizing `WORKING` panes first,
/// then `BLOCKED`, then remaining active panes.
fn collect_quick_inspect_panes(
    model: &crate::core::PanesViewModel<'_>,
    limit: usize,
) -> Vec<QuickInspectTarget> {
    let mut ranked: Vec<(u8, QuickInspectTarget)> = Vec::new();
    for group in &model.groups {
        for item in &group.items {
            let (status_label, tone) = crate::core::classify_herdr_pane_badge(
                item.meta.and_then(|m| m.agent_status.as_deref()),
                item.meta.is_none_or(|m| m.seen),
            );
            let priority = match status_label {
                "WORKING" => 0,
                "BLOCKED" => 1,
                _ => 2,
            };
            let tab_or_pane = if !group.tab_id.trim().is_empty() {
                group.tab_id.trim()
            } else {
                item.pane.pane_id.as_str()
            };
            let label = format!("{}:{}", item.pane.machine, tab_or_pane);
            ranked.push((
                priority,
                QuickInspectTarget {
                    machine: item.pane.machine.clone(),
                    pane_id: item.pane.pane_id.clone(),
                    label,
                    status_label,
                    tone,
                },
            ));
        }
    }
    ranked.sort_by_key(|(prio, _)| *prio);
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, target)| target)
        .collect()
}

impl crate::shell::CockpitApp {
    pub(crate) fn view_panes(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let auth = self.caller_auth_context();
        let hc_connection_bar = self.view_hc_connection_bar(p);
        let model = crate::core::build_panes_view_model(
            &self.snapshot.attempts,
            &self.snapshot.panes,
            &self.snapshot.pane_meta,
            &self.filter,
        );

        let left_panel = self.view_panes_list_panel(p, &model, &auth, true);
        let detail_panel = match &self.rio_session {
            Some(session) => self.view_rio_session_panel(session, &auth),
            None => self.view_pane_empty_deck(p, &model),
        };
        let right_col = iced::widget::column![detail_panel, self.view_pane_nudge_bar(p)]
            .spacing(12)
            .width(iced::Length::Fill);

        let body = crate::views::adaptive_split(left_panel, right_col)
            .min_row_width(PANES_SPLIT_MIN_WIDTH)
            .spacing(12.0)
            .ratio(crate::views::AdaptiveSplitRatio::Portions(5, 6));

        iced::widget::column![hc_connection_bar, body]
            .spacing(12)
            .width(iced::Length::Fill)
            .into()
    }

    fn view_pane_empty_deck<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        model: &crate::core::PanesViewModel<'a>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let targets = collect_quick_inspect_panes(model, QUICK_INSPECT_LIMIT);
        let mut body = iced::widget::column![
            iced::widget::text(
                "Click INSPECT on any pane to stream live output & send a nudge",
            )
            .font(crate::views::FONT_MONO_BOLD)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            iced::widget::text(
                "Live terminal capture, ANSI scrollback, DIFF mode, and interactive steering appear here.",
            )
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(8)
        .width(iced::Length::Fill);

        if !targets.is_empty() {
            body = body
                .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
            body = body.push(
                iced::widget::text("QUICK INSPECT — TOP ACTIVE PANES")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
            );
            let quick_buttons: Vec<iced::Element<'a, crate::shell::Message>> = targets
                .into_iter()
                .map(|target| {
                    let btn_row = iced::widget::row![
                        crate::views::signal_badge(p, target.tone, target.status_label.to_owned()),
                        iced::widget::text(target.label)
                            .font(crate::views::FONT_MONO_BOLD)
                            .size(11)
                            .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(6)
                    .align_y(iced::Alignment::Center);
                    iced::widget::button(btn_row)
                        .style(crate::theme::secondary_button_style(p))
                        .padding([5, 10])
                        .on_press(crate::shell::Message::OpenRioPane(
                            target.machine,
                            target.pane_id,
                        ))
                        .into()
                })
                .collect();
            body = body.push(
                crate::views::wrap_row(quick_buttons)
                    .spacing(6.0)
                    .line_spacing(6.0),
            );
        }

        let deck = iced::widget::column![
            crate::views::panel_header(p, "LIVE OBSERVATION DECK", "STANDBY · SELECT A PANE"),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            iced::widget::container(body)
                .padding([16, 16])
                .width(iced::Length::Fill),
        ]
        .width(iced::Length::Fill);

        iced::widget::container(deck)
            .width(iced::Length::Fill)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn view_panes_list_panel<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        model: &crate::core::PanesViewModel<'a>,
        auth: &crate::core::CallerAuthContext<'_>,
        bounded_scroll: bool,
    ) -> iced::Element<'a, crate::shell::Message> {
        let header_right = Self::format_panes_header_right(model);

        let mut list_rows = iced::widget::column![
            crate::views::panel_header(p, "LIVE ATTEMPTS & HERDR PANES", header_right),
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        ];

        let mut sections = iced::widget::column![].width(iced::Length::Fill);
        let mut section_count = 0usize;
        for group in &model.groups {
            if section_count > 0 {
                sections = sections.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            section_count += 1;
            sections = sections.push(self.view_pane_group_section(p, group, auth));
        }

        if !model.unlinked_attempts.is_empty() {
            if section_count > 0 {
                sections = sections.push(
                    iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
                );
            }
            section_count += 1;
            sections = sections.push(self.view_unlinked_attempts_section(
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
        } else if bounded_scroll {
            list_rows = list_rows.push(
                iced::widget::container(
                    iced::widget::scrollable(
                        iced::widget::container(sections)
                            .padding(iced::Padding {
                                top: 0.0,
                                right: 6.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                            .width(iced::Length::Fill),
                    )
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::new()
                            .width(4)
                            .scroller_width(4)
                            .spacing(2),
                    ))
                    .style(crate::theme::scrollable_style(p))
                    .width(iced::Length::Fill),
                )
                .max_height(PANES_MASTER_MAX_HEIGHT)
                .width(iced::Length::Fill),
            );
        } else {
            list_rows = list_rows.push(sections);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_inspect_prioritizes_working_then_blocked_panes() {
        let panes = vec![
            crate::core::PaneRow {
                machine: "aspen3".to_owned(),
                pane_id: "t1".to_owned(),
                command: "omp".to_owned(),
                title: "done-pane".to_owned(),
                ..crate::core::PaneRow::default()
            },
            crate::core::PaneRow {
                machine: "britton-desktop".to_owned(),
                pane_id: "t2".to_owned(),
                command: "omp".to_owned(),
                title: "working-pane".to_owned(),
                ..crate::core::PaneRow::default()
            },
            crate::core::PaneRow {
                machine: "britton-desktop".to_owned(),
                pane_id: "t3".to_owned(),
                command: "omp".to_owned(),
                title: "blocked-pane".to_owned(),
                ..crate::core::PaneRow::default()
            },
        ];
        let mut meta = std::collections::BTreeMap::new();
        meta.insert(
            crate::core::pane_meta_key("aspen3", "t1"),
            crate::core::HerdrPaneMeta {
                agent_status: Some("done".to_owned()),
                seen: true,
                ..crate::core::HerdrPaneMeta::default()
            },
        );
        meta.insert(
            crate::core::pane_meta_key("britton-desktop", "t2"),
            crate::core::HerdrPaneMeta {
                agent_status: Some("working".to_owned()),
                seen: true,
                ..crate::core::HerdrPaneMeta::default()
            },
        );
        meta.insert(
            crate::core::pane_meta_key("britton-desktop", "t3"),
            crate::core::HerdrPaneMeta {
                agent_status: Some("blocked".to_owned()),
                seen: true,
                ..crate::core::HerdrPaneMeta::default()
            },
        );
        let model = crate::core::build_panes_view_model(&[], &panes, &meta, "");
        let targets = collect_quick_inspect_panes(&model, 2);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets.first().map(|t| t.pane_id.as_str()), Some("t2"));
        assert_eq!(targets.first().map(|t| t.status_label), Some("WORKING"));
        assert_eq!(targets.get(1).map(|t| t.pane_id.as_str()), Some("t3"));
        assert_eq!(targets.get(1).map(|t| t.status_label), Some("BLOCKED"));
    }
}
