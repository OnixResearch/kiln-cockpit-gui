//! Inbox decision-answering and Live Pane terminal tail preview inside the Action Deck.

pub(super) fn render_inbox_action<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    id: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let items = crate::core::upgrade::build_inbox_items(&app.snapshot);
    let Some(item) = items.into_iter().find(|i| i.id == id) else {
        return empty_hint(p, "Inbox item resolved or no longer pending.");
    };

    let mut col = iced::widget::column![
        iced::widget::text(item.title)
            .font(crate::views::FONT_MONO_BOLD)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        iced::widget::text(item.detail)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        crate::views::chrome::copy_chip(p, crate::core::abbreviate_id(&item.id, 14), item.id.clone()),
    ]
    .spacing(8)
    .width(iced::Length::Fill);

    col = col.push(render_inbox_controls(app, p, &item.id, item.kind));

    iced::widget::container(col)
        .padding(10)
        .width(iced::Length::Fill)
        .into()
}

fn render_inbox_controls<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    item_id: &str,
    kind: crate::core::upgrade::InboxItemKind,
) -> iced::Element<'a, crate::shell::Message> {
    if matches!(kind, crate::core::upgrade::InboxItemKind::BlockedPane)
        && let Some((machine, pane_id)) = item_id.split_once(':')
    {
        return iced::widget::row![
            iced::widget::button(
                iced::widget::text("ATTACH LIVE RIO")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::primary_button_style(p))
            .padding([6, 10])
            .on_press(crate::shell::Message::OpenRioPane(
                machine.to_owned(),
                pane_id.to_owned(),
            )),
            iced::widget::button(
                iced::widget::text("ALL PANES ->")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([6, 10])
            .on_press(crate::shell::Message::SelectTab(
                crate::core::CockpitTab::Panes,
            )),
        ]
        .spacing(6)
        .into();
    }
    if !matches!(kind, crate::core::upgrade::InboxItemKind::OpenDecision) {
        return iced::widget::button(
            iced::widget::text("HANDLE IN FULL INBOX ->")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 10])
        .on_press(crate::shell::Message::SelectTab(
            crate::core::CockpitTab::Inbox,
        ))
        .into();
    }
    let draft = app
        .hud
        .decision_drafts
        .get(item_id)
        .cloned()
        .unwrap_or_default();
    let dec_id = item_id.to_owned();
    let submit_id = item_id.to_owned();
    let submit_text = draft.clone();
    iced::widget::column![
        iced::widget::text_input("Type operator decision answer…", &draft)
            .style(crate::theme::input_style(p))
            .on_input(move |text| {
                crate::shell::Message::Ui(crate::shell::UiMsg::DecisionDraftChanged {
                    id: dec_id.clone(),
                    text,
                })
            })
            .padding([6, 8])
            .size(11),
        iced::widget::button(
            iced::widget::text("STAGE ANSWER [ENTER]")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 10])
        .on_press_maybe((!submit_text.trim().is_empty()).then_some(
            crate::shell::Message::Ui(crate::shell::UiMsg::SubmitDecisionAnswer {
                id: submit_id,
                text: submit_text,
            }),
        )),
    ]
    .spacing(6)
    .width(iced::Length::Fill)
    .into()
}

pub(super) fn render_pane_action<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    machine: &str,
    pane_id: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let meta = app
        .snapshot
        .pane_meta
        .get(&crate::core::pane_meta_key(machine, pane_id));
    let pane = app
        .snapshot
        .panes
        .iter()
        .find(|row| row.machine == machine && row.pane_id == pane_id);

    let title = meta
        .and_then(|m| {
            m.terminal_title_stripped
                .as_deref()
                .or(m.pane_label.as_deref())
                .or(m.name.as_deref())
        })
        .unwrap_or(pane_id);
    let cwd = meta
        .and_then(|m| m.foreground_cwd.as_deref().or(m.cwd.as_deref()))
        .unwrap_or("—");

    let actions = pane_action_buttons(p, machine, pane_id);
    let terminal_box = pane_terminal_preview(app, machine, pane_id);
    let cmd = meta
        .and_then(|m| m.foreground_cmd.as_deref().or(m.agent.as_deref()))
        .or_else(|| pane.map(|row| row.command.as_str()))
        .unwrap_or("—");
    let now_ms = crate::client::unix_now_ms();
    let (badge_label, badge_tone) = crate::core::format_herdr_status_badge(meta);
    let mut proto_chips: Vec<iced::Element<'a, crate::shell::Message>> =
        vec![crate::views::signal_badge(p, badge_tone, badge_label)];
    if let Some(m) = meta {
        if let Some(unseen) = m.unseen_turns
            && unseen > 0
        {
            proto_chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Warning,
                format!("+{unseen} NEW"),
            ));
        }
        if let Some(turn) = m.turn {
            proto_chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Queued,
                format!("T#{turn}"),
            ));
        }
        if let Some(since_ms) = m.status_ms {
            proto_chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Queued,
                crate::core::format_herdr_elapsed_age(since_ms, now_ms),
            ));
        }
        if m.backend
            .as_deref()
            .is_some_and(|b| b.eq_ignore_ascii_case("rex"))
        {
            proto_chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                "REX".to_owned(),
            ));
        }
        if m.osc7501_reported == Some(true) {
            let label = match m.status_records_count {
                Some(n) if n > 1 => format!("OSC 7501 · {n}"),
                _ => "OSC 7501".to_owned(),
            };
            proto_chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                label,
            ));
        }
        if let Some(resume_prog) = &m.resume_program {
            proto_chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Success,
                format!("7577 {resume_prog}"),
            ));
        }
        for port in m.listening_ports.iter().take(4) {
            proto_chips.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Queued,
                format!(":{port}"),
            ));
        }
    }
    let mut col = iced::widget::column![
        iced::widget::text(format!("{machine} · {title}"))
            .font(crate::views::FONT_MONO_BOLD)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        crate::views::wrap_row(proto_chips)
            .spacing(5.0)
            .line_spacing(3.0),
    ]
    .spacing(8)
    .width(iced::Length::Fill);
    if let Some(msg) = meta.and_then(|m| m.status_msg.as_deref()) {
        col = col.push(
            iced::widget::text(msg.to_owned())
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.warning)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }
    col = col
        .push(
            iced::widget::text(format!("CMD {cmd} · CWD {cwd}"))
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        )
        .push(actions)
        .push(terminal_box);
    iced::widget::container(col)
        .padding(10)
        .width(iced::Length::Fill)
        .into()
}

fn pane_action_buttons<'a>(
    p: crate::theme::KilnPalette,
    machine: &str,
    pane_id: &str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::button(
            iced::widget::text("ATTACH LIVE RIO")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 9])
        .on_press(crate::shell::Message::OpenRioPane(
            machine.to_owned(),
            pane_id.to_owned(),
        )),
        iced::widget::button(
            iced::widget::text("REFRESH TAIL")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press(crate::shell::Message::Ui(
            crate::shell::UiMsg::DeckSelect(crate::core::factory::DeckFocus::Pane {
                machine: machine.to_owned(),
                pane_id: pane_id.to_owned(),
            }),
        )),
    ]
    .spacing(6)
    .into()
}

fn pane_terminal_preview<'a>(
    app: &'a crate::shell::CockpitApp,
    machine: &str,
    pane_id: &str,
) -> iced::Element<'a, crate::shell::Message> {
    let preview_text = match &app.hud.deck_pane_preview {
        Some((m, pid, lines)) if m == machine && pid == pane_id && !lines.is_empty() => {
            lines.join("\n")
        }
        _ if app.hud.deck_pane_loading => "Capturing live terminal tail…".to_owned(),
        _ => "Click REFRESH TAIL or ATTACH LIVE RIO to stream live output.".to_owned(),
    };
    iced::widget::container(
        iced::widget::text(preview_text)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(crate::theme::SIDEBAR_FG)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .padding(8)
    .width(iced::Length::Fill)
    .style(|_t: &iced::Theme| iced::widget::container::Style {
        text_color: Some(crate::theme::SIDEBAR_FG),
        background: Some(iced::Background::Color(crate::theme::SIDEBAR_BG)),
        border: crate::theme::square_border(crate::theme::SIDEBAR_MUTED, 1.0),
        shadow: crate::theme::no_shadow(),
    })
    .into()
}

pub(super) fn empty_hint<'a>(
    p: crate::theme::KilnPalette,
    msg: &'static str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::text(msg)
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
    )
    .padding(12)
    .into()
}
