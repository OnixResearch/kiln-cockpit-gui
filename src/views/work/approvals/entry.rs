//! Single PR contributor approval row with approve/reject buttons.

fn status_tone(status: &str, is_pending: bool) -> crate::theme::SignalTone {
    if is_pending {
        crate::theme::SignalTone::Warning
    } else if status.eq_ignore_ascii_case("approved") {
        crate::theme::SignalTone::Success
    } else if status.eq_ignore_ascii_case("rejected") {
        crate::theme::SignalTone::Danger
    } else {
        crate::theme::SignalTone::Queued
    }
}

fn detail_line(appr: &crate::core::PrApprovalView) -> String {
    let rev_short: String = appr.revision.chars().take(12).collect();
    let cand_short = crate::core::abbreviate_id(&appr.candidate_id, 14);
    let author = if appr.author.is_empty() {
        "unknown"
    } else {
        appr.author.as_str()
    };
    let rev = if rev_short.is_empty() {
        "n/a"
    } else {
        rev_short.as_str()
    };
    let mut detail = format!("author: {author}  ·  candidate: {cand_short}  ·  rev: {rev}");
    if let Some(decided_by) = &appr.decided_by {
        detail.push_str(&format!("  ·  by: {decided_by}"));
    }
    if let Some(reason) = &appr.reason {
        detail.push_str(&format!("  ·  {reason}"));
    }
    detail
}

fn decision_buttons<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    appr: &'a crate::core::PrApprovalView,
    is_pending: bool,
) -> (
    iced::Element<'a, crate::shell::Message>,
    iced::Element<'a, crate::shell::Message>,
) {
    let auth = app.caller_auth_context();
    let approve_msg = crate::core::prove_pr_approval_decision(
        &auth,
        &kiln_fleet_core::action_witnesses::PrApprovalDecisionInput {
            approval_id: &appr.approval_id,
            repository: Some(appr.repository.as_str()),
            candidate_id: &appr.candidate_id,
            is_pending,
            approve: true,
            reason: Some("approved via kiln-cockpit-gui"),
        },
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::DecidePrApproval {
            witness,
        })
    });
    let reject_msg = crate::core::prove_pr_approval_decision(
        &auth,
        &kiln_fleet_core::action_witnesses::PrApprovalDecisionInput {
            approval_id: &appr.approval_id,
            repository: Some(appr.repository.as_str()),
            candidate_id: &appr.candidate_id,
            is_pending,
            approve: false,
            reason: Some("rejected via kiln-cockpit-gui"),
        },
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::DecidePrApproval {
            witness,
        })
    });
    let approve_btn = iced::widget::button(
        iced::widget::text("APPROVE")
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::primary_button_style(p))
    .padding([5, 10])
    .on_press_maybe(approve_msg)
    .into();
    let reject_btn = iced::widget::button(
        iced::widget::text("REJECT")
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::danger_button_style(p))
    .padding([5, 10])
    .on_press_maybe(reject_msg)
    .into();
    (approve_btn, reject_btn)
}

pub(super) fn render_row<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    appr: &'a crate::core::PrApprovalView,
) -> iced::Element<'a, crate::shell::Message> {
    let is_pending = appr.status.eq_ignore_ascii_case("pending");
    let tone = status_tone(&appr.status, is_pending);
    let detail = detail_line(appr);

    let mut appr_row = iced::widget::row![
        iced::widget::column![
            crate::views::wrap_row(vec![
                iced::widget::text(format!("{}#{}", appr.repository, appr.pull_request_number))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(13)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
                crate::views::signal_badge(p, tone, appr.status.to_uppercase()),
                iced::widget::text(crate::core::abbreviate_id(&appr.approval_id, 14))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            ])
            .spacing(8.0),
            iced::widget::text(detail)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(4)
        .width(iced::Length::Fill),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);

    if is_pending {
        let (approve_btn, reject_btn) = decision_buttons(app, p, appr, is_pending);
        appr_row = appr_row.push(approve_btn).push(reject_btn);
    }

    iced::widget::container(appr_row)
        .padding([10, 16])
        .width(iced::Length::Fill)
        .into()
}
