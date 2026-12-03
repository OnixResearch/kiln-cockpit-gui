//! Inline PR reorder controls and Tier-3 unwind-warning eject confirmation panel.

pub(super) struct ActionSpec<'a> {
    pub(super) row_item: &'a crate::core::MergeQueueUnifiedRow,
    pub(super) queue_len: usize,
    pub(super) can_mutate: bool,
    pub(super) actor: Option<&'a str>,
}

fn build_reorder_items<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: &ActionSpec<'_>,
    pos: usize,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    let pr = spec.row_item.entry.pr_number;
    let auth = app.caller_auth_context();
    let actor_str = spec.actor.unwrap_or("");
    let can_submit_reorder = app.prove_merge_train_reorder_input(pr).is_ok();
    let top_action = u64::try_from(pos)
        .ok()
        .zip(u64::try_from(spec.queue_len).ok())
        .and_then(|(current_pos, queue_len)| {
            crate::core::prove_merge_train_reorder(
                &auth,
                &kiln_fleet_core::action_witnesses::MergeTrainReorderInput {
                    actor: actor_str,
                    pr_number: pr,
                    current_position: Some(current_pos),
                    new_position: 1,
                    queue_len,
                },
            )
            .ok()
        })
        .map(|witness| {
            crate::shell::Message::RequestMutation(
                crate::core::PendingMutation::MergeTrainReorder { witness },
            )
        });

    vec![
        iced::widget::text("POS")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
        iced::widget::text_input(&format!("{pos}"), &app.mq_reorder_pos_input)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueReorderPosChanged)
            .padding([4, 6])
            .size(11)
            .width(iced::Length::Fixed(46.0))
            .into(),
        iced::widget::button(
            iced::widget::text("REORDER")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 8])
        .on_press_maybe(
            can_submit_reorder.then_some(crate::shell::Message::SubmitMergeQueueReorder(pr)),
        )
        .into(),
        iced::widget::button(
            iced::widget::text("TOP")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 8])
        .on_press_maybe(top_action)
        .into(),
    ]
}

pub(super) fn build_reorder_and_eject_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    spec: &ActionSpec<'_>,
) -> iced::Element<'a, crate::shell::Message> {
    let pr = spec.row_item.entry.pr_number;
    let reorder_items = match spec.row_item.position {
        Some(pos) => build_reorder_items(app, p, spec, pos),
        None => Vec::new(),
    };
    iced::widget::row![
        crate::views::wrap_row(reorder_items)
            .spacing(6.0)
            .line_spacing(6.0),
        iced::widget::button(
            iced::widget::text("EJECT…")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::danger_button_style(p))
        .padding([5, 10])
        .on_press_maybe(
            spec.can_mutate
                .then_some(crate::shell::Message::OpenMergeQueueEjectConfirm(pr)),
        ),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn build_unwind_danger_banner<'a>(
    p: crate::theme::KilnPalette,
    pr: u64,
    batch_id: Option<&str>,
) -> iced::Element<'a, crate::shell::Message> {
    let batch_label = batch_id.map_or_else(
        || "active batch".to_owned(),
        |b| format!("batch {}", crate::core::abbreviate_id(b, 12)),
    );
    iced::widget::container(
        iced::widget::text(format!(
            "DANGER: Ejecting in-flight PR #{pr} will CANCEL {batch_label} CI and unwind the merge train!"
        ))
        .font(crate::views::FONT_MONO_BOLD)
        .size(10)
        .color(p.danger)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    )
    .padding([6, 8])
    .width(iced::Length::Fill)
    .style(crate::theme::error_banner_style(p))
    .into()
}

pub(super) fn build_eject_confirm_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    row_item: &crate::core::MergeQueueUnifiedRow,
) -> iced::Element<'a, crate::shell::Message> {
    let pr = row_item.entry.pr_number;
    let can_confirm_eject = app.prove_merge_train_eject(pr).is_ok();
    let mut eject_box = iced::widget::column![
        iced::widget::text(format!("TIER-3 CONFIRMATION · DEQUEUE / EJECT PR #{pr}"))
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.danger),
    ]
    .spacing(6);

    if row_item.will_unwind_on_eject {
        eject_box = eject_box.push(build_unwind_danger_banner(
            p,
            pr,
            row_item.batch_id.as_deref(),
        ));
    }

    eject_box = eject_box
        .push(
            iced::widget::text_input("Required eject reason (audit trail)…", &app.mq_eject_reason)
                .style(crate::theme::input_style(p))
                .on_input(crate::shell::Message::MergeQueueEjectReasonChanged)
                .padding([6, 8])
                .size(11)
                .width(iced::Length::Fill),
        )
        .push(
            iced::widget::row![
                iced::widget::button(
                    iced::widget::text("CONFIRM EJECT")
                        .font(crate::views::FONT_MONO_BOLD)
                        .size(10),
                )
                .style(crate::theme::danger_button_style(p))
                .padding([5, 10])
                .on_press_maybe(
                    can_confirm_eject.then_some(crate::shell::Message::SubmitMergeQueueEject(pr)),
                ),
                iced::widget::button(
                    iced::widget::text("CANCEL")
                        .font(crate::views::FONT_MONO)
                        .size(10),
                )
                .style(crate::theme::secondary_button_style(p))
                .padding([5, 10])
                .on_press(crate::shell::Message::CloseMergeQueueEjectConfirm),
            ]
            .spacing(6),
        );

    iced::widget::container(eject_box)
        .padding([8, 10])
        .width(iced::Length::Fill)
        .style(crate::theme::confirm_banner_style(p))
        .into()
}
