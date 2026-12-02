//! Inline pull-request enqueue panel (`POST /v1/merge-train/enqueue`).

pub(crate) fn build_enqueue_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    mt: &'a crate::core::MergeTrainStatusView,
) -> iced::Element<'a, crate::shell::Message> {
    let form = &app.mq_enqueue_form;
    let can_submit_enqueue = app.prove_merge_train_enqueue_form().is_ok();
    let repo_placeholder = mt.repository.as_deref().unwrap_or("onixresearch/kiln");

    let row1 = build_enqueue_row_one(form, p, repo_placeholder);
    let row2 = build_enqueue_row_two(form, p);
    let row3 = build_enqueue_row_three(form.reviewed, can_submit_enqueue, p);

    iced::widget::container(iced::widget::column![
        crate::views::panel_header(
            p,
            "ENQUEUE PULL REQUEST",
            "POST /V1/MERGE-TRAIN/ENQUEUE · DEV-ONLY GUARD",
        ),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(iced::widget::column![row1, row2, row3].spacing(8))
            .padding([10, 14]),
    ])
    .width(iced::Length::Fill)
    .style(crate::theme::framed_panel_style(p))
    .into()
}

fn build_enqueue_row_one<'a>(
    form: &'a crate::core::MergeTrainEnqueueForm,
    p: crate::theme::KilnPalette,
    repo_placeholder: &'a str,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text_input("PR # (e.g. 412)", &form.pr_number)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueEnqueuePrChanged)
            .padding([6, 8])
            .size(11)
            .width(iced::Length::Fixed(110.0)),
        iced::widget::text_input(repo_placeholder, &form.repository)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueEnqueueRepoChanged)
            .padding([6, 8])
            .size(11)
            .width(iced::Length::FillPortion(2)),
        iced::widget::text_input("dev", &form.target_branch)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueEnqueueBranchChanged)
            .padding([6, 8])
            .size(11)
            .width(iced::Length::Fixed(96.0)),
        iced::widget::text_input("Head SHA (7+ hex)", &form.head_sha)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueEnqueueShaChanged)
            .padding([6, 8])
            .size(11)
            .width(iced::Length::FillPortion(2)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

fn build_enqueue_row_two<'a>(
    form: &'a crate::core::MergeTrainEnqueueForm,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text_input("Author", &form.author)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueEnqueueAuthorChanged)
            .padding([6, 8])
            .size(11)
            .width(iced::Length::FillPortion(2)),
        iced::widget::text_input("Change ID (optional)", &form.change_id)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueEnqueueChangeIdChanged)
            .padding([6, 8])
            .size(11)
            .width(iced::Length::FillPortion(2)),
        iced::widget::text_input("Touched paths (comma-separated)", &form.touched_paths)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::MergeQueueEnqueuePathsChanged)
            .padding([6, 8])
            .size(11)
            .width(iced::Length::FillPortion(4)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn build_enqueue_row_three<'a>(
    is_reviewed: bool,
    can_submit_enqueue: bool,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let reviewed_label = if is_reviewed {
        "REVIEWED [OK]"
    } else {
        "REVIEWED ?"
    };
    iced::widget::row![
        iced::widget::button(
            iced::widget::text(reviewed_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_reviewed))
        .padding([6, 10])
        .on_press(crate::shell::Message::ToggleMergeQueueEnqueueReviewed),
        iced::widget::horizontal_space(),
        iced::widget::button(
            iced::widget::text("ENQUEUE PR")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 12])
        .on_press_maybe(
            can_submit_enqueue.then_some(crate::shell::Message::SubmitMergeQueueEnqueue)
        ),
        iced::widget::button(
            iced::widget::text("CANCEL")
                .font(crate::views::FONT_MONO)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([6, 10])
        .on_press(crate::shell::Message::ToggleMergeQueueEnqueueForm),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}
