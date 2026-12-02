//! Quick inline action buttons for a queued work item row.

pub(super) struct RowContext<'a, 'b> {
    pub(super) row: &'a crate::core::WorkRow,
    pub(super) meta: Option<&'a crate::core::WorkItemMeta>,
    pub(super) auth: &'b crate::core::CallerAuthContext<'b>,
    pub(super) item_key: &'b str,
    pub(super) item_id: &'b str,
    pub(super) status: &'static str,
    pub(super) expected_rv: Option<u64>,
    pub(super) is_inspected: bool,
}

fn state_button<'a>(
    p: crate::theme::KilnPalette,
    ctx: &RowContext<'a, '_>,
) -> Option<iced::Element<'a, crate::shell::Message>> {
    if ctx.status == "LAT" {
        let promote_msg =
            crate::core::prove_work_promote_fleet(ctx.auth, ctx.item_id, &ctx.row.repository)
                .ok()
                .map(|witness| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::PromoteWorkFleet {
                            witness,
                            title: ctx.row.title.clone(),
                            interactive: true,
                        },
                    )
                });
        return Some(
            iced::widget::button(
                iced::widget::text("-> FLEET")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([4, 7])
            .on_press_maybe(promote_msg)
            .into(),
        );
    }
    if ctx.status == "EXH" {
        let attempt_count = ctx.meta.map_or(ctx.row.attempt_count, |m| {
            m.attempt_count.max(ctx.row.attempt_count)
        });
        let budget_attempts = ctx.meta.and_then(|m| m.budget_attempts).unwrap_or(0);
        let retry_msg = crate::core::prove_work_budget_reset(
            ctx.auth,
            ctx.item_id,
            &ctx.row.repository,
            attempt_count,
            budget_attempts,
        )
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::ResetWorkBudget {
                witness,
                title: ctx.row.title.clone(),
                add_attempts: 2,
            })
        });
        return Some(
            iced::widget::button(
                iced::widget::text("+2 RETRY")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([4, 7])
            .on_press_maybe(retry_msg)
            .into(),
        );
    }
    None
}

fn boost_button<'a>(
    p: crate::theme::KilnPalette,
    ctx: &RowContext<'a, '_>,
) -> Option<iced::Element<'a, crate::shell::Message>> {
    if ctx.row.priority >= 90 {
        return None;
    }
    let current_prio = u8::try_from(ctx.row.priority).ok()?;
    let boost_msg = crate::core::prove_work_reprioritize(
        ctx.auth,
        ctx.item_id,
        &ctx.row.repository,
        current_prio,
        90,
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::ReprioritizeWork {
            witness,
            title: ctx.row.title.clone(),
            expected_rv: ctx.expected_rv,
        })
    });
    Some(
        iced::widget::button(
            iced::widget::text("BOOST")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 7])
        .on_press_maybe(boost_msg)
        .into(),
    )
}

fn cancel_button<'a>(
    p: crate::theme::KilnPalette,
    ctx: &RowContext<'a, '_>,
) -> iced::Element<'a, crate::shell::Message> {
    let cancel_msg = crate::core::prove_work_cancel(ctx.auth, ctx.item_id, &ctx.row.repository)
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::CancelWork {
                witness,
                title: ctx.row.title.clone(),
                reason: crate::core::DEFAULT_WORK_CANCEL_REASON.to_owned(),
            })
        });
    iced::widget::button(
        iced::widget::text("CANCEL")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::danger_button_style(p))
    .padding([4, 7])
    .on_press_maybe(cancel_msg)
    .into()
}

pub(super) fn row_buttons<'a>(
    p: crate::theme::KilnPalette,
    ctx: &RowContext<'a, '_>,
) -> iced::Element<'a, crate::shell::Message> {
    let mut actions: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(4);
    actions.push(
        iced::widget::button(
            iced::widget::text(if ctx.is_inspected { "CLOSE" } else { "INSPECT" })
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, ctx.is_inspected))
        .padding([4, 7])
        .on_press(crate::shell::Message::ToggleInspectWork(
            ctx.item_key.to_owned(),
        ))
        .into(),
    );

    if !ctx.item_id.is_empty() {
        if let Some(btn) = state_button(p, ctx) {
            actions.push(btn);
        }
        if let Some(btn) = boost_button(p, ctx) {
            actions.push(btn);
        }
        actions.push(cancel_button(p, ctx));
    }

    crate::views::wrap_row(actions)
        .spacing(4.0)
        .line_spacing(4.0)
        .into()
}
