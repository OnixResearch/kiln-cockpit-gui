//! Live Herdr Core (`hc`) panes, per-user connection selector/form, and Rio terminal view.

use iced::widget::{
    button, canvas, column, container, horizontal_rule, horizontal_space, row, text, text_input,
};
use iced::{Alignment, Element, Length};

use crate::client;
use crate::core::{
    ApiTokenAction, HC_ALL_CONNECTION_ID, PaneInputKind, PendingMutation, attempt_effective_state,
    build_panes_view_model, classify_attempt_phase_tone, classify_herdr_pane_badge,
    derive_pane_control_ui_at, effective_hc_connections, find_hc_connection_profile,
    format_hc_connection_chip_label, format_hc_connection_header_badge, format_herdr_pane_subtitle,
    format_viewing_indicator, is_removable_hc_connection, prove_attempt_interrupt,
    prove_attempt_prompt, prove_pane_control_acquire, prove_pane_control_release,
    prove_pane_window_input, viewers_for_pane,
};
use crate::rio_terminal::{HcTransportKind, RioTerminalAction, RioTerminalCanvas};
use crate::theme::{self, BRAND_RED, EDITOR_FG, EDITOR_MUTED, KilnPalette, SignalTone};
use crate::views::{
    FONT_MONO, FONT_MONO_BOLD, FONT_MONO_BOLD_ITALIC, FONT_MONO_ITALIC, RIO_VIEWPORT_HEIGHT,
    panel_header, signal_badge, wrap_row,
};
use crate::{CockpitApp, Message};

impl CockpitApp {
    fn view_hc_connection_bar(&self, p: KilnPalette) -> Element<'_, Message> {
        let auth = self.caller_auth_context();
        let connections = effective_hc_connections(&self.snapshot.hc_connections);
        let mut conn_items: Vec<Element<'_, Message>> = Vec::with_capacity(connections.len());

        for conn in &connections {
            let is_active = conn.id.eq_ignore_ascii_case(&self.active_hc_connection);
            let chip_label = format_hc_connection_chip_label(conn);
            let conn_id = conn.id.clone();
            let chip_btn = button(
                text(chip_label)
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, is_active))
            .padding([5, 10])
            .on_press(Message::SelectHcConnection(conn_id));

            if is_removable_hc_connection(conn) {
                let can_remove = self.prove_hc_remove(&conn.id, &conn.label).is_ok();
                let rem_id = conn.id.clone();
                let rem_label = conn.label.clone();
                conn_items.push(
                    row![
                        chip_btn,
                        button(
                            text("REMOVE")
                                .font(FONT_MONO_BOLD)
                                .size(10)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::danger_button_style(p))
                        .padding([5, 7])
                        .on_press_maybe(
                            can_remove
                                .then_some(Message::RequestRemoveHcConnection(rem_id, rem_label,)),
                        ),
                    ]
                    .spacing(3)
                    .align_y(Alignment::Center)
                    .into(),
                );
            } else {
                conn_items.push(chip_btn.into());
            }
        }

        let can_open_register = self.hc_show_register_form
            || (auth.is_connected() && auth.permits_action(ApiTokenAction::ManageClaims));
        let chip_header = row![
            text("HC CONNECTION")
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::None),
            horizontal_space(),
            button(
                text(if self.hc_show_register_form {
                    "CLOSE FORM"
                } else {
                    "+ CONNECT HC"
                })
                .font(FONT_MONO_BOLD)
                .size(11)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, self.hc_show_register_form))
            .padding([5, 10])
            .on_press_maybe(can_open_register.then_some(Message::ToggleHcRegisterForm)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut bar_col = column![
            chip_header,
            wrap_row(conn_items).spacing(6.0).line_spacing(6.0),
        ]
        .spacing(8);

        if let Some(active_prof) =
            find_hc_connection_profile(&self.active_hc_connection, &connections)
            && !active_prof.id.eq_ignore_ascii_case(HC_ALL_CONNECTION_ID)
        {
            let mut details = vec![
                format!("ID: {}", active_prof.id),
                format!("OWNER: @{}", active_prof.owner),
                format!("SOURCE: {}", active_prof.source.to_uppercase()),
            ];
            if let Some(sock) = active_prof.socket_path.as_deref() {
                details.push(format!("HERDR_SOCKET={sock}"));
            }
            if let Some(hm) = active_prof.herdr_machine.as_deref() {
                details.push(format!("HERDR={hm}"));
            }
            if let Some(m) = active_prof.machine.as_deref() {
                details.push(format!("HOST={m}"));
            }
            bar_col = bar_col.push(
                text(details.join("  ·  "))
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            );
        }

        if self.hc_show_register_form {
            let form = &self.hc_register_form;
            let can_register = self.prove_hc_register_form().is_ok();
            let label_input = text_input("Label (required, e.g. alice-local)", &form.label)
                .style(theme::input_style(p))
                .on_input(Message::HcRegisterLabelChanged)
                .width(Length::FillPortion(2))
                .padding([6, 10])
                .size(12);
            let label_input = if can_register {
                label_input.on_submit(Message::SubmitHcRegister)
            } else {
                label_input
            };
            let socket_input = text_input(
                "Local socket_path (optional, e.g. /run/user/1001/herdr-core/daemon.sock)",
                &form.socket_path,
            )
            .style(theme::input_style(p))
            .on_input(Message::HcRegisterSocketChanged)
            .width(Length::FillPortion(3))
            .padding([6, 10])
            .size(12);
            let socket_input = if can_register {
                socket_input.on_submit(Message::SubmitHcRegister)
            } else {
                socket_input
            };
            let herdr_machine_input =
                text_input("herdr_machine alias (optional)", &form.herdr_machine)
                    .style(theme::input_style(p))
                    .on_input(Message::HcRegisterHerdrMachineChanged)
                    .width(Length::FillPortion(2))
                    .padding([6, 10])
                    .size(12);
            let herdr_machine_input = if can_register {
                herdr_machine_input.on_submit(Message::SubmitHcRegister)
            } else {
                herdr_machine_input
            };
            let machine_input = text_input("Fleet machine (optional, e.g. aspen3)", &form.machine)
                .style(theme::input_style(p))
                .on_input(Message::HcRegisterMachineChanged)
                .width(Length::FillPortion(2))
                .padding([6, 10])
                .size(12);
            let machine_input = if can_register {
                machine_input.on_submit(Message::SubmitHcRegister)
            } else {
                machine_input
            };
            let form_panel = container(
                column![
                    row![
                        text("CONNECT PER-USER HC")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text("POST /v1/hc/connections/register")
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                    row![label_input, socket_input]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    row![
                        herdr_machine_input,
                        machine_input,
                        button(
                            text("REGISTER")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::primary_button_style(p))
                        .padding([6, 12])
                        .on_press_maybe(can_register.then_some(Message::SubmitHcRegister)),
                        button(
                            text("CANCEL")
                                .font(FONT_MONO_BOLD)
                                .size(11)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([6, 10])
                        .on_press(Message::ToggleHcRegisterForm),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(8),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(theme::table_head_style(p));

            bar_col = bar_col
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(form_panel);
        }

        container(bar_col)
            .padding([10, 14])
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    pub(crate) fn view_panes(&self, p: KilnPalette) -> Element<'_, Message> {
        let auth = self.caller_auth_context();
        let hc_connection_bar = self.view_hc_connection_bar(p);
        let nudge_bar = container(
            row![
                text("NUDGE PROMPT")
                    .font(FONT_MONO_BOLD)
                    .size(11)
                    .color(p.muted_foreground),
                text_input(
                    "Operator message delivered to selected attempt…",
                    &self.nudge_text
                )
                .style(theme::input_style(p))
                .on_input(Message::NudgeChanged)
                .width(Length::Fill)
                .padding([7, 10])
                .size(12),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(theme::framed_panel_style(p));

        let model = build_panes_view_model(
            &self.snapshot.attempts,
            &self.snapshot.panes,
            &self.snapshot.pane_meta,
            &self.filter,
        );

        let mut blocked_count = 0usize;
        let mut working_count = 0usize;
        let mut done_count = 0usize;
        let mut visible_pane_count = 0usize;
        for group in &model.groups {
            for item in &group.items {
                visible_pane_count += 1;
                let (label, _) = classify_herdr_pane_badge(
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
        let header_right = if visible_pane_count == 0 && model.unlinked_attempts.is_empty() {
            "STEERING & CAPTURE".to_owned()
        } else {
            format!(
                "{blocked_count} BLK · {working_count} WRK · {done_count} DONE · {visible_pane_count} PANES"
            )
        };

        let mut list_rows = column![
            panel_header(p, "LIVE ATTEMPTS & HERDR PANES", header_right),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let mut section_count = 0usize;

        for group in &model.groups {
            if section_count > 0 {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            section_count += 1;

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

            list_rows = list_rows.push(
                container(
                    row![
                        text(group_heading)
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                        text(group_count_label)
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([6, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            );

            for item in &group.items {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

                let pane = item.pane;
                let meta = item.meta;
                let (badge_label, badge_tone) = classify_herdr_pane_badge(
                    meta.and_then(|m| m.agent_status.as_deref()),
                    meta.is_none_or(|m| m.seen),
                );
                let is_viewing = self
                    .rio_session
                    .as_ref()
                    .is_some_and(|s| s.machine == pane.machine && s.pane_id == pane.pane_id);
                let is_capturing = self
                    .capture_in_flight
                    .as_ref()
                    .is_some_and(|(m, pid)| m == &pane.machine && pid == &pane.pane_id);

                let primary_label = item
                    .attempt
                    .map(|a| a.agent_name.clone())
                    .or_else(|| meta.and_then(|m| m.name.clone()))
                    .or_else(|| meta.and_then(|m| m.pane_label.clone()))
                    .unwrap_or_else(|| pane.pane_id.clone());

                let mut title_items: Vec<Element<'_, Message>> = vec![
                    signal_badge(p, badge_tone, badge_label.to_owned()),
                    text(primary_label.clone())
                        .font(FONT_MONO_BOLD)
                        .size(13)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                ];

                if primary_label != pane.pane_id {
                    title_items.push(
                        text(&pane.pane_id)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None)
                            .into(),
                    );
                }

                if let Some(a) = item.attempt {
                    title_items.push(signal_badge(
                        p,
                        classify_attempt_phase_tone(&a.phase),
                        a.phase.to_uppercase(),
                    ));
                    title_items.push(
                        text(format!("{}  #{}", a.kind, a.fence))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::None)
                            .into(),
                    );
                }

                if let Some(m) = meta {
                    if m.focused {
                        title_items.push(signal_badge(p, SignalTone::Info, "FOCUSED".to_owned()));
                    }
                    if let Some(scroll) = &m.scroll
                        && scroll.offset_from_bottom > 0
                    {
                        title_items.push(signal_badge(
                            p,
                            SignalTone::Queued,
                            format!("UP:{}", scroll.offset_from_bottom),
                        ));
                    }
                }

                let other_viewers = viewers_for_pane(
                    &self.snapshot.presence,
                    &pane.machine,
                    &pane.pane_id,
                    self.snapshot.whoami.as_ref(),
                );
                if let Some(viewing_label) = format_viewing_indicator(&other_viewers) {
                    title_items.push(
                        text(viewing_label)
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.info)
                            .wrapping(text::Wrapping::None)
                            .into(),
                    );
                }

                let subtitle = format_herdr_pane_subtitle(meta, &pane.command, &pane.title);
                let mut left_col = column![wrap_row(title_items).spacing(8.0).line_spacing(4.0)]
                    .spacing(4)
                    .width(Length::Fill);
                if let Some(a) = item.attempt {
                    left_col = left_col.push(
                        text(format!("{}  ·  {subtitle}", a.repository))
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    );
                } else {
                    left_col = left_col.push(
                        text(subtitle)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    );
                }

                let mut action_row = row![left_col].spacing(8).align_y(Alignment::Center);

                if let Some(a) = item.attempt {
                    let prompt_action = prove_attempt_prompt(
                        &auth,
                        &a.attempt_id,
                        attempt_effective_state(a),
                        &a.agent_name,
                        &self.nudge_text,
                    )
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::PromptAttempt {
                            witness,
                            agent_name: a.agent_name.clone(),
                        })
                    });
                    let interrupt_action = prove_attempt_interrupt(
                        &auth,
                        &a.attempt_id,
                        attempt_effective_state(a),
                        &a.agent_name,
                    )
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::InterruptAttempt {
                            witness,
                            agent_name: a.agent_name.clone(),
                        })
                    });
                    action_row = action_row
                        .push(
                            button(
                                text("PROMPT")
                                    .font(FONT_MONO_BOLD)
                                    .size(11)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::primary_button_style(p))
                            .padding([5, 10])
                            .on_press_maybe(prompt_action),
                        )
                        .push(
                            button(
                                text("INTERRUPT")
                                    .font(FONT_MONO_BOLD)
                                    .size(11)
                                    .wrapping(text::Wrapping::None),
                            )
                            .style(theme::danger_button_style(p))
                            .padding([5, 10])
                            .on_press_maybe(interrupt_action),
                        );
                }

                let capture_label = if is_capturing {
                    "OPENING…"
                } else if is_viewing {
                    "VIEWING"
                } else {
                    "OPEN RIO"
                };
                let capture_highlighted = is_viewing || is_capturing;

                action_row = action_row.push(
                    button(
                        text(capture_label)
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::action_button_style(p, capture_highlighted))
                    .padding([5, 10])
                    .on_press(Message::OpenRioPane(
                        pane.machine.clone(),
                        pane.pane_id.clone(),
                    )),
                );

                list_rows =
                    list_rows.push(container(action_row).padding([10, 16]).width(Length::Fill));
            }
        }

        if !model.unlinked_attempts.is_empty() {
            if section_count > 0 {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
            }
            section_count += 1;

            list_rows = list_rows.push(
                container(
                    row![
                        text("UNLINKED ACTIVE ATTEMPTS")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .color(p.foreground),
                        horizontal_space(),
                        text(format!("{} ATTEMPTS", model.unlinked_attempts.len()))
                            .font(FONT_MONO)
                            .size(10)
                            .color(p.muted_foreground),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([6, 16])
                .width(Length::Fill)
                .style(theme::table_head_style(p)),
            );

            for a in &model.unlinked_attempts {
                list_rows = list_rows.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
                let prompt_action = prove_attempt_prompt(
                    &auth,
                    &a.attempt_id,
                    attempt_effective_state(a),
                    &a.agent_name,
                    &self.nudge_text,
                )
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::PromptAttempt {
                        witness,
                        agent_name: a.agent_name.clone(),
                    })
                });
                let interrupt_action = prove_attempt_interrupt(
                    &auth,
                    &a.attempt_id,
                    attempt_effective_state(a),
                    &a.agent_name,
                )
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::InterruptAttempt {
                        witness,
                        agent_name: a.agent_name.clone(),
                    })
                });
                let unlinked_title: Vec<Element<'_, Message>> = vec![
                    text(&a.agent_name)
                        .font(FONT_MONO_BOLD)
                        .size(13)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    signal_badge(
                        p,
                        classify_attempt_phase_tone(&a.phase),
                        a.phase.to_uppercase(),
                    ),
                    text(format!("{}@{}  #{}", a.kind, a.machine, a.fence))
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None)
                        .into(),
                ];
                let attempt_row = row![
                    column![
                        wrap_row(unlinked_title).spacing(8.0).line_spacing(4.0),
                        text(&a.repository)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    button(
                        text("PROMPT")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::primary_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(prompt_action),
                    button(
                        text("INTERRUPT")
                            .font(FONT_MONO_BOLD)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(p))
                    .padding([5, 10])
                    .on_press_maybe(interrupt_action),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill);

                list_rows =
                    list_rows.push(container(attempt_row).padding([10, 16]).width(Length::Fill));
            }
        }

        if section_count == 0 {
            list_rows = list_rows.push(
                container(
                    text("No active attempts or matching Herdr panes.")
                        .font(FONT_MONO)
                        .size(12)
                        .color(p.muted_foreground),
                )
                .padding(16),
            );
        }

        let mut col = column![
            hc_connection_bar,
            nudge_bar,
            container(list_rows)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p)),
        ]
        .spacing(12);

        if let Some(session) = &self.rio_session {
            let dark_p = KilnPalette::dark();
            let transport_tone = match session.transport {
                HcTransportKind::LivePty => SignalTone::Success,
                HcTransportKind::CoordinatorStream => SignalTone::Info,
                HcTransportKind::HttpSnapshot => SignalTone::Queued,
            };
            let hc_badge = format_hc_connection_header_badge(
                &session.connection_id,
                &self.snapshot.hc_connections,
            );
            let hc_tone = if session
                .connection_id
                .eq_ignore_ascii_case(HC_ALL_CONNECTION_ID)
            {
                SignalTone::Queued
            } else {
                SignalTone::Info
            };
            let now_ms = client::unix_now_ms();
            let holder = self.current_pane_control_holder();
            let ctrl_ui = derive_pane_control_ui_at(
                self.pane_control.as_ref(),
                self.snapshot.whoami.as_ref(),
                Some(now_ms),
            );
            let can_toggle_interactive = self.rio_interactive
                || (auth.is_connected() && auth.permits_action(ApiTokenAction::PaneControl));
            let can_acquire_ctrl = prove_pane_control_acquire(
                &auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
                false,
            )
            .is_ok();
            let can_release_ctrl = prove_pane_control_release(
                &auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
            )
            .is_ok();
            let can_takeover_ctrl = prove_pane_control_acquire(
                &auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
                true,
            )
            .is_ok();
            let can_paste = self.rio_interactive
                && prove_pane_window_input(
                    &auth,
                    &session.machine,
                    &session.pane_id,
                    holder.as_ref(),
                    now_ms,
                    PaneInputKind::Paste,
                    Some("x"),
                )
                .is_ok();
            let can_ctrl_c = prove_pane_window_input(
                &auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
                PaneInputKind::SendKeys,
                Some("C-c"),
            )
            .is_ok();
            let can_esc = prove_pane_window_input(
                &auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
                PaneInputKind::SendKeys,
                Some("Escape"),
            )
            .is_ok();
            let can_interrupt_pane = prove_pane_window_input(
                &auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
                PaneInputKind::Interrupt,
                None,
            )
            .is_ok();
            let can_quick_send = prove_pane_window_input(
                &auth,
                &session.machine,
                &session.pane_id,
                holder.as_ref(),
                now_ms,
                PaneInputKind::SendText,
                Some(&self.rio_quick_send),
            )
            .is_ok();
            let mut rio_left: Vec<Element<'_, Message>> = vec![
                text(format!(
                    "RIO · {}:{}  {}×{}",
                    session.machine, session.pane_id, session.grid.columns, session.grid.rows
                ))
                .font(FONT_MONO_BOLD)
                .size(11)
                .color(EDITOR_FG)
                .wrapping(text::Wrapping::WordOrGlyph)
                .into(),
                signal_badge(dark_p, hc_tone, hc_badge),
                signal_badge(
                    dark_p,
                    transport_tone,
                    session.transport.badge_label().to_owned(),
                ),
                signal_badge(dark_p, ctrl_ui.tone, ctrl_ui.pill_label),
                button(
                    text(if self.rio_interactive {
                        "INTERACTIVE"
                    } else {
                        "OBSERVE"
                    })
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
                )
                .style(theme::action_button_style(dark_p, self.rio_interactive))
                .padding([3, 8])
                .on_press_maybe(can_toggle_interactive.then_some(Message::ToggleRioMode))
                .into(),
            ];

            if ctrl_ui.show_acquire {
                rio_left.push(
                    button(
                        text("ACQUIRE CTRL")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::primary_button_style(dark_p))
                    .padding([3, 8])
                    .on_press_maybe(can_acquire_ctrl.then_some(Message::AcquirePaneControl(false)))
                    .into(),
                );
            }
            if ctrl_ui.show_release {
                rio_left.push(
                    button(
                        text("RELEASE CTRL")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::sidebar_control_button_style())
                    .padding([3, 8])
                    .on_press_maybe(can_release_ctrl.then_some(Message::ReleasePaneControl(false)))
                    .into(),
                );
            }
            if ctrl_ui.show_takeover {
                rio_left.push(
                    button(
                        text("TAKE CTRL")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::danger_button_style(dark_p))
                    .padding([3, 8])
                    .on_press_maybe(can_takeover_ctrl.then_some(Message::AcquirePaneControl(true)))
                    .into(),
                );
            }

            if session.osc_summary.is_some() {
                rio_left.push(signal_badge(
                    dark_p,
                    SignalTone::Info,
                    "OSC 7501".to_owned(),
                ));
            }
            if session.http_truncated {
                rio_left.push(signal_badge(
                    dark_p,
                    SignalTone::Warning,
                    "TRUNCATED".to_owned(),
                ));
            }
            if let Some(fmt) = &session.http_format
                && session.transport == HcTransportKind::HttpSnapshot
            {
                rio_left.push(
                    text(fmt.to_uppercase())
                        .font(FONT_MONO)
                        .size(10)
                        .color(EDITOR_MUTED)
                        .wrapping(text::Wrapping::None)
                        .into(),
                );
            }

            if self.rio_focused {
                rio_left.push(signal_badge(
                    dark_p,
                    if self.rio_interactive {
                        SignalTone::Success
                    } else {
                        SignalTone::Info
                    },
                    "FOCUSED".to_owned(),
                ));
            }
            if session.display_offset > 0 {
                rio_left.push(signal_badge(
                    dark_p,
                    SignalTone::Warning,
                    format!("SCROLL +{}", session.display_offset),
                ));
                rio_left.push(
                    button(
                        text("BOTTOM")
                            .font(FONT_MONO_BOLD)
                            .size(10)
                            .wrapping(text::Wrapping::None),
                    )
                    .style(theme::sidebar_control_button_style())
                    .padding([3, 8])
                    .on_press(Message::RioAction(RioTerminalAction::ScrollToBottom))
                    .into(),
                );
            }

            let mut rio_right_items: Vec<Element<'_, Message>> = Vec::new();

            if session.transport == HcTransportKind::HttpSnapshot {
                rio_right_items.push(signal_badge(
                    dark_p,
                    if self.pane_capture_live {
                        SignalTone::Success
                    } else {
                        SignalTone::Queued
                    },
                    if self.pane_capture_live {
                        "POLL 3S".to_owned()
                    } else {
                        "PAUSED".to_owned()
                    },
                ));
                rio_right_items.push(
                    button(
                        text(if self.pane_capture_live {
                            "PAUSE"
                        } else {
                            "RESUME"
                        })
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                    )
                    .style(theme::sidebar_control_button_style())
                    .padding([3, 8])
                    .on_press(Message::TogglePaneCaptureLive)
                    .into(),
                );
            }

            rio_right_items.extend([
                button(
                    text("COPY")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::sidebar_control_button_style())
                .padding([3, 8])
                .on_press(Message::RioCopy)
                .into(),
                button(
                    text("PASTE")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::sidebar_control_button_style())
                .padding([3, 8])
                .on_press_maybe(
                    can_paste.then_some(Message::RioAction(RioTerminalAction::PasteRequested)),
                )
                .into(),
                button(
                    text("CTRL+C")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::sidebar_control_button_style())
                .padding([3, 8])
                .on_press_maybe(can_ctrl_c.then_some(Message::RioSendCtrlC))
                .into(),
                button(
                    text("ESC")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::sidebar_control_button_style())
                .padding([3, 8])
                .on_press_maybe(can_esc.then_some(Message::RioSendEsc))
                .into(),
                button(
                    text("INTERRUPT")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::danger_button_style(dark_p))
                .padding([3, 8])
                .on_press_maybe(can_interrupt_pane.then_some(Message::RioInterruptPane))
                .into(),
                button(
                    text("DETACH")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::sidebar_control_button_style())
                .padding([3, 8])
                .on_press(Message::DetachRio)
                .into(),
            ]);

            let header_col = column![
                wrap_row(rio_left).spacing(6.0).line_spacing(4.0),
                wrap_row(rio_right_items).spacing(6.0).line_spacing(4.0),
            ]
            .spacing(6)
            .width(Length::Fill);

            let mut preview = column![
                header_col,
                horizontal_rule(1).style(theme::sidebar_rule_style()),
            ]
            .spacing(8);

            if let Some(osc) = &session.osc_summary {
                preview = preview.push(text(osc).font(FONT_MONO_BOLD).size(11).color(BRAND_RED));
            }
            if let Some(err) = &session.last_error {
                preview = preview.push(text(err).font(FONT_MONO).size(10).color(EDITOR_MUTED));
            }

            let rio_canvas = canvas(RioTerminalCanvas {
                grid: &session.grid,
                history_size: session.history_size,
                display_offset: session.display_offset,
                interactive: self.rio_interactive,
                focused: self.rio_focused,
                cursor_blink_on: self.rio_cursor_blink_on(),
                font_normal: FONT_MONO,
                font_bold: FONT_MONO_BOLD,
                font_italic: FONT_MONO_ITALIC,
                font_bold_italic: FONT_MONO_BOLD_ITALIC,
                on_action: Message::RioAction,
            })
            .width(Length::Fill)
            .height(Length::Fixed(RIO_VIEWPORT_HEIGHT));

            let quick_send_input = text_input("Send text to terminal…", &self.rio_quick_send)
                .style(theme::input_style(dark_p))
                .on_input(Message::RioQuickSendChanged)
                .padding([6, 10])
                .size(12)
                .width(Length::Fill);
            let quick_send_input = if can_quick_send {
                quick_send_input.on_submit(Message::RioQuickSendSubmit)
            } else {
                quick_send_input
            };
            let quick_send_bar = row![
                quick_send_input,
                button(
                    text("SEND")
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::primary_button_style(dark_p))
                .padding([6, 12])
                .on_press_maybe(can_quick_send.then_some(Message::RioQuickSendSubmit)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            preview = preview.push(rio_canvas).push(quick_send_bar);

            col = col.push(
                container(preview)
                    .padding(14)
                    .width(Length::Fill)
                    .style(theme::terminal_panel_style()),
            );
        }

        col.into()
    }
}
