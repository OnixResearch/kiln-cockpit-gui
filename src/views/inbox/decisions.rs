//! NEEDS ATTENTION queue: urgency-sorted open decisions, PR approvals, stuck
//! finalizers, and blocked attempts with 1-click answers and jump links.

const ALL_CLEAR: &str =
    "ALL CLEAR — 0 OPEN DECISIONS, 0 STUCK FINALIZERS, 0 PENDING APPROVALS";

/// Urgency pip color and badge tone; semantic `danger`/`warning`/`muted_foreground` keep NASA Red reserved for identity.
fn urgency_marks(
    p: crate::theme::KilnPalette,
    urgency: crate::core::upgrade::InboxUrgency,
) -> (iced::Color, crate::theme::SignalTone) {
    match urgency {
        crate::core::upgrade::InboxUrgency::Critical => {
            (p.danger, crate::theme::SignalTone::Danger)
        }
        crate::core::upgrade::InboxUrgency::ActionNeeded => {
            (p.warning, crate::theme::SignalTone::Warning)
        }
        crate::core::upgrade::InboxUrgency::Warning => {
            (p.muted_foreground, crate::theme::SignalTone::Queued)
        }
    }
}

fn kind_label(kind: crate::core::upgrade::InboxItemKind) -> &'static str {
    match kind {
        crate::core::upgrade::InboxItemKind::OpenDecision => "DECISION",
        crate::core::upgrade::InboxItemKind::BlockedPane => "HERDR AGENT",
        crate::core::upgrade::InboxItemKind::PendingApproval => "PR APPROVAL",
        crate::core::upgrade::InboxItemKind::StuckFinalizer => "FINALIZER",
        crate::core::upgrade::InboxItemKind::BlockedAttempt => "BLOCKED",
    }
}

/// Tab holding the remediation surface for `kind` (decisions are answered inline).
fn jump_target(kind: crate::core::upgrade::InboxItemKind) -> Option<crate::core::CockpitTab> {
    match kind {
        crate::core::upgrade::InboxItemKind::OpenDecision => None,
        crate::core::upgrade::InboxItemKind::BlockedPane => Some(crate::core::CockpitTab::Panes),
        crate::core::upgrade::InboxItemKind::PendingApproval => {
            Some(crate::core::CockpitTab::Work)
        }
        crate::core::upgrade::InboxItemKind::StuckFinalizer => {
            Some(crate::core::CockpitTab::Machines)
        }
        crate::core::upgrade::InboxItemKind::BlockedAttempt => {
            Some(crate::core::CockpitTab::Panes)
        }
    }
}

fn item_header<'a>(
    p: crate::theme::KilnPalette,
    item: &crate::core::upgrade::InboxItem,
) -> iced::Element<'a, crate::shell::Message> {
    let (pip, tone) = urgency_marks(p, item.urgency);
    let mut cells: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        crate::theme::status_dot(pip, 8.0),
        crate::views::signal_badge(p, tone, item.urgency.label().to_owned()),
        super::mono_label(kind_label(item.kind).to_owned(), 10)
            .color(p.muted_foreground)
            .into(),
        iced::widget::text(item.title.clone())
            .font(crate::views::FONT_SANS_SEMI)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
    ];
    if let Some(machine) = &item.machine {
        cells.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Queued,
            format!("HOST {machine}"),
        ));
    }
    cells.push(crate::views::chrome::copy_chip(
        p,
        crate::core::abbreviate_id(&item.id, 14),
        item.id.clone(),
    ));
    if matches!(item.kind, crate::core::upgrade::InboxItemKind::BlockedPane)
        && let Some((machine, pane_id)) = item.id.split_once(':')
    {
        let label = if cfg!(target_arch = "wasm32") {
            "INSPECT"
        } else {
            "OPEN RIO"
        };
        cells.push(
            iced::widget::button(super::mono_label(label.to_owned(), 10))
                .style(crate::theme::primary_button_style(p))
                .padding([3, 8])
                .on_press(crate::shell::Message::OpenRioPane(
                    machine.to_owned(),
                    pane_id.to_owned(),
                ))
                .into(),
        );
    }
    if let Some(tab) = jump_target(item.kind) {
        cells.push(
            iced::widget::button(super::mono_label("JUMP ->".to_owned(), 10))
                .style(crate::theme::secondary_button_style(p))
                .padding([3, 8])
                .on_press(crate::shell::Message::SelectTab(tab))
                .into(),
        );
    }
    crate::views::wrap_row(cells)
        .spacing(8.0)
        .line_spacing(4.0)
        .into()
}

fn option_buttons<'a>(
    p: crate::theme::KilnPalette,
    row: &crate::core::upgrade::FleetDecisionRow,
    is_allowed: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let buttons: Vec<iced::Element<'a, crate::shell::Message>> = row
        .options
        .iter()
        .map(|option| {
            let msg = is_allowed.then(|| {
                super::ui(crate::shell::UiMsg::SubmitDecisionAnswer {
                    id: row.id.clone(),
                    text: option.clone(),
                })
            });
            iced::widget::button(super::mono_label(option.clone(), 10))
                .style(crate::theme::secondary_button_style(p))
                .padding([4, 10])
                .on_press_maybe(msg)
                .into()
        })
        .collect();
    crate::views::wrap_row(buttons)
        .spacing(6.0)
        .line_spacing(4.0)
        .into()
}

fn reply_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    id: &str,
    is_allowed: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let draft = app.hud.decision_drafts.get(id).map_or("", String::as_str);
    let submit = (is_allowed && !draft.trim().is_empty()).then(|| {
        super::ui(crate::shell::UiMsg::SubmitDecisionAnswer {
            id: id.to_owned(),
            text: draft.to_owned(),
        })
    });
    let draft_id = id.to_owned();
    iced::widget::row![
        iced::widget::text_input("Custom reply…", draft)
            .font(crate::views::FONT_MONO)
            .size(11)
            .padding([5, 8])
            .width(iced::Length::Fill)
            .style(crate::theme::input_style(p))
            .on_input(move |text| {
                super::ui(crate::shell::UiMsg::DecisionDraftChanged {
                    id: draft_id.clone(),
                    text,
                })
            })
            .on_submit_maybe(submit.clone()),
        iced::widget::button(super::mono_label("ANSWER".to_owned(), 10))
            .style(crate::theme::primary_button_style(p))
            .padding([5, 12])
            .on_press_maybe(submit),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// Question, attempt badge, 1-click options, and custom reply for an open decision.
fn answer_block<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    row: &crate::core::upgrade::FleetDecisionRow,
) -> iced::Element<'a, crate::shell::Message> {
    let auth = app.caller_auth_context();
    let refusal = crate::core::upgrade::prove_decision_answer(&auth, &row.id, "x").err();
    let is_allowed = refusal.is_none();
    let mut head: Vec<iced::Element<'a, crate::shell::Message>> = vec![
        iced::widget::text(row.question.clone())
            .font(crate::views::FONT_SANS)
            .size(12)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .into(),
    ];
    if let Some(attempt) = &row.attempt_id {
        head.push(crate::views::signal_badge(
            p,
            crate::theme::SignalTone::Info,
            format!("ATTEMPT {}", crate::core::abbreviate_id(attempt, 14)),
        ));
    }
    let heading = crate::views::wrap_row(head).spacing(8.0).line_spacing(4.0);
    let mut col = iced::widget::column![heading]
        .spacing(6)
        .width(iced::Length::Fill);
    if !row.options.is_empty() {
        col = col.push(option_buttons(p, row, is_allowed));
    }
    col = col.push(reply_row(app, p, &row.id, is_allowed));
    if let Some(reason) = refusal {
        col = col.push(
            iced::widget::text(reason)
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.warning),
        );
    }
    col.into()
}

fn item_card<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    item: &crate::core::upgrade::InboxItem,
) -> iced::Element<'a, crate::shell::Message> {
    let mut col = iced::widget::column![item_header(p, item)]
        .spacing(6)
        .width(iced::Length::Fill);
    if !item.detail.is_empty() {
        col = col.push(
            iced::widget::text(item.detail.clone())
                .font(crate::views::FONT_MONO)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }
    let open_row = (item.kind == crate::core::upgrade::InboxItemKind::OpenDecision)
        .then(|| app.snapshot.decisions.iter().find(|row| row.id == item.id))
        .flatten();
    if let Some(row) = open_row {
        col = col.push(answer_block(app, p, row));
    }
    iced::widget::container(col)
        .padding([10, 12])
        .width(iced::Length::Fill)
        .into()
}

/// NEEDS ATTENTION panel built from the current snapshot.
pub(super) fn queue(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let items = crate::core::upgrade::build_inbox_items(&app.snapshot);
    let mut col = iced::widget::column![
        crate::views::panel_header(p, "NEEDS ATTENTION", format!("{} OPEN", items.len())),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
    ]
    .width(iced::Length::Fill);
    if items.is_empty() {
        col = col.push(
            iced::widget::container(
                iced::widget::text(ALL_CLEAR)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.success)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            )
            .padding(16)
            .width(iced::Length::Fill),
        );
    }
    for item in &items {
        col = col
            .push(item_card(app, p, item))
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)));
    }
    iced::widget::container(col)
        .width(iced::Length::Fill)
        .style(crate::theme::framed_panel_style(p))
        .into()
}
