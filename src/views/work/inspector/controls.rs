//! Priority, retry, mode-switch, Cairn dispatch, and cancel buttons for the work drawer.

pub(super) struct DrawerTarget<'a, 'b> {
    pub(super) row: &'a crate::core::WorkRow,
    pub(super) meta: Option<&'a crate::core::WorkItemMeta>,
    pub(super) item_id: &'b str,
    pub(super) cairn_change_id: Option<&'b str>,
}

fn cairn_buttons<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    w: &'a crate::core::WorkRow,
    cid: &str,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    let mut items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(2);
    let can_launch_cairn_slurm = app
        .prove_slurm_cairn_dag_launch_for(&w.repository, Some(cid))
        .is_ok();
    items.push(
        iced::widget::button(
            iced::widget::text("LAUNCH ON SLURM")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 10])
        .on_press_maybe(can_launch_cairn_slurm.then(|| {
            crate::shell::Message::RunSlurmCairnDagForChange {
                repository: w.repository.clone(),
                change_id: cid.to_owned(),
                dry_run: false,
            }
        }))
        .into(),
    );
    if app.modules.is_enabled(crate::core::CockpitTab::Cairn) {
        items.push(
            iced::widget::button(
                iced::widget::text("OPEN IN CAIRN")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 9])
            .on_press(crate::shell::Message::OpenWorkInCairn(
                w.repository.clone(),
                cid.to_owned(),
            ))
            .into(),
        );
    }
    items
}

fn reprioritize_msg(
    auth: &crate::core::CallerAuthContext<'_>,
    target: &DrawerTarget<'_, '_>,
    expected_rv: Option<u64>,
    current_prio: Option<u8>,
    new_prio: u16,
) -> Option<crate::shell::Message> {
    let prio = current_prio?;
    crate::core::prove_work_reprioritize(
        auth,
        target.item_id,
        &target.row.repository,
        prio,
        new_prio,
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::ReprioritizeWork {
            witness,
            title: target.row.title.clone(),
            expected_rv,
        })
    })
}

fn priority_buttons<'a>(
    p: crate::theme::KilnPalette,
    auth: &crate::core::CallerAuthContext<'_>,
    target: &DrawerTarget<'a, '_>,
    expected_rv: Option<u64>,
) -> [iced::Element<'a, crate::shell::Message>; 3] {
    let bounded = target.row.priority.min(crate::core::MAX_WORK_PRIORITY);
    let current_prio = u8::try_from(bounded).ok();
    let p_minus_10 = current_prio.map_or(1, |v| u16::from(v.saturating_sub(10).max(1)));
    let p_plus_10 = current_prio.map_or(255, |v| u16::from(v.saturating_add(10)));
    let p_minus_msg = reprioritize_msg(auth, target, expected_rv, current_prio, p_minus_10);
    let p_plus_msg = reprioritize_msg(auth, target, expected_rv, current_prio, p_plus_10);
    let boost_p90_msg = (target.row.priority < 90)
        .then(|| reprioritize_msg(auth, target, expected_rv, current_prio, 90))
        .flatten();
    [
        iced::widget::button(
            iced::widget::text("P-10")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(p_minus_msg)
        .into(),
        iced::widget::button(
            iced::widget::text("P+10")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(p_plus_msg)
        .into(),
        iced::widget::button(
            iced::widget::text("BOOST P90")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(boost_p90_msg)
        .into(),
    ]
}

fn budget_and_mode_buttons<'a>(
    p: crate::theme::KilnPalette,
    auth: &crate::core::CallerAuthContext<'_>,
    target: &DrawerTarget<'a, '_>,
) -> [iced::Element<'a, crate::shell::Message>; 2] {
    let is_next_interactive = !target.row.interactive;
    let attempt_count = target.meta.map_or(target.row.attempt_count, |m| {
        m.attempt_count.max(target.row.attempt_count)
    });
    let budget_attempts = target.meta.and_then(|m| m.budget_attempts).unwrap_or(0);
    let retry_msg = crate::core::prove_work_budget_reset(
        auth,
        target.item_id,
        &target.row.repository,
        attempt_count,
        budget_attempts,
    )
    .ok()
    .map(|witness| {
        crate::shell::Message::RequestMutation(crate::core::PendingMutation::ResetWorkBudget {
            witness,
            title: target.row.title.clone(),
            add_attempts: 2,
        })
    });
    let promote_msg =
        crate::core::prove_work_promote_fleet(auth, target.item_id, &target.row.repository)
            .ok()
            .map(|witness| {
                crate::shell::Message::RequestMutation(
                    crate::core::PendingMutation::PromoteWorkFleet {
                        witness,
                        title: target.row.title.clone(),
                        interactive: is_next_interactive,
                    },
                )
            });
    let mode_label = if is_next_interactive {
        "-> FLEET"
    } else {
        "-> LATTICE"
    };
    [
        iced::widget::button(
            iced::widget::text("+2 RETRY")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(retry_msg)
        .into(),
        iced::widget::button(
            iced::widget::text(mode_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(promote_msg)
        .into(),
    ]
}

fn cancel_button<'a>(
    p: crate::theme::KilnPalette,
    auth: &crate::core::CallerAuthContext<'_>,
    target: &DrawerTarget<'a, '_>,
) -> iced::Element<'a, crate::shell::Message> {
    let cancel_msg = crate::core::prove_work_cancel(auth, target.item_id, &target.row.repository)
        .ok()
        .map(|witness| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::CancelWork {
                witness,
                title: target.row.title.clone(),
                reason: crate::core::DEFAULT_WORK_CANCEL_REASON.to_owned(),
            })
        });
    iced::widget::button(
        iced::widget::text("CANCEL WORK")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .style(crate::theme::danger_button_style(p))
    .padding([5, 10])
    .on_press_maybe(cancel_msg)
    .into()
}

pub(super) fn render_bar<'a>(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    target: &DrawerTarget<'a, '_>,
) -> iced::Element<'a, crate::shell::Message> {
    let auth = app.caller_auth_context();
    let expected_rv = app.current_expected_rv();
    let mut left_items: Vec<iced::Element<'a, crate::shell::Message>> = Vec::with_capacity(7);
    if let Some(cid) = target.cairn_change_id {
        left_items.extend(cairn_buttons(app, p, target.row, cid));
    }
    if !target.item_id.is_empty() {
        left_items.extend(priority_buttons(p, &auth, target, expected_rv));
        left_items.extend(budget_and_mode_buttons(p, &auth, target));
    }
    let mut row = iced::widget::row![crate::views::wrap_row(left_items)]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .width(iced::Length::Fill);
    if !target.item_id.is_empty() {
        row = row.push(cancel_button(p, &auth, target));
    }
    row.into()
}
