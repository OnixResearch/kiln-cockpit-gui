//! Operator work admission form.

struct LabeledSpec<'a> {
    label: &'static str,
    placeholder: &'static str,
    value: &'a str,
    input_width: iced::Length,
    col_width: Option<iced::Length>,
    on_input: fn(String) -> crate::shell::Message,
}

fn labeled_input<'a>(
    p: crate::theme::KilnPalette,
    spec: LabeledSpec<'a>,
) -> iced::Element<'a, crate::shell::Message> {
    let col = iced::widget::column![
        iced::widget::text(spec.label)
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground),
        iced::widget::text_input(spec.placeholder, spec.value)
            .style(crate::theme::input_style(p))
            .on_input(spec.on_input)
            .padding([6, 9])
            .size(12)
            .width(spec.input_width),
    ]
    .spacing(3);
    match spec.col_width {
        Some(width) => col.width(width).into(),
        None => col.into(),
    }
}

fn mode_column<'a>(
    p: crate::theme::KilnPalette,
    is_interactive: bool,
) -> iced::Element<'a, crate::shell::Message> {
    let mode_label = if is_interactive { "FLEET" } else { "LATTICE" };
    iced::widget::column![
        iced::widget::text("MODE")
            .font(crate::views::FONT_MONO)
            .size(9)
            .color(p.muted_foreground),
        iced::widget::button(
            iced::widget::text(mode_label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, is_interactive))
        .padding([7, 10])
        .on_press(crate::shell::Message::ToggleWorkAdmitInteractive),
    ]
    .spacing(3)
    .into()
}

fn top_fields(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.work_admit_form;
    iced::widget::row![
        labeled_input(
            p,
            LabeledSpec {
                label: "REPOSITORY",
                placeholder: "owner/repo",
                value: &form.repository,
                input_width: iced::Length::Fill,
                col_width: Some(iced::Length::FillPortion(2)),
                on_input: crate::shell::Message::WorkAdmitRepoChanged,
            },
        ),
        labeled_input(
            p,
            LabeledSpec {
                label: "WORK TITLE",
                placeholder: "Work title",
                value: &form.title,
                input_width: iced::Length::Fill,
                col_width: Some(iced::Length::FillPortion(3)),
                on_input: crate::shell::Message::WorkAdmitTitleChanged,
            },
        ),
        labeled_input(
            p,
            LabeledSpec {
                label: "PRIO",
                placeholder: "1..255",
                value: &form.priority,
                input_width: iced::Length::Fixed(64.0),
                col_width: None,
                on_input: crate::shell::Message::WorkAdmitPriorityChanged,
            },
        ),
        labeled_input(
            p,
            LabeledSpec {
                label: "BUDGET",
                placeholder: "1..10",
                value: &form.budget_attempts,
                input_width: iced::Length::Fixed(60.0),
                col_width: None,
                on_input: crate::shell::Message::WorkAdmitBudgetChanged,
            },
        ),
        mode_column(p, form.interactive),
    ]
    .spacing(8)
    .align_y(iced::Alignment::End)
    .into()
}

fn bottom_fields(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.work_admit_form;
    let submit_msg = app
        .prove_work_admit_form()
        .ok()
        .map(|_| crate::shell::Message::SubmitWorkAdmit);
    iced::widget::row![
        iced::widget::text_input(
            "Requested outcome / prompt for agent…",
            &form.requested_outcome
        )
        .style(crate::theme::input_style(p))
        .on_input(crate::shell::Message::WorkAdmitOutcomeChanged)
        .padding([6, 9])
        .size(12)
        .width(iced::Length::FillPortion(3)),
        iced::widget::text_input(
            "Permitted paths (comma-separated, optional)",
            &form.permitted_paths
        )
        .style(crate::theme::input_style(p))
        .on_input(crate::shell::Message::WorkAdmitPathsChanged)
        .padding([6, 9])
        .size(12)
        .width(iced::Length::FillPortion(2)),
        iced::widget::button(
            iced::widget::text("ADMIT")
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([6, 14])
        .on_press_maybe(submit_msg),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

pub(super) fn render_form(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    iced::widget::container(
        iced::widget::column![
            iced::widget::row![
                iced::widget::text("ADMIT OPERATOR WORK ITEM")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(p.foreground),
                iced::widget::horizontal_space(),
                iced::widget::text("POST /v1/work/admit")
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground),
            ]
            .align_y(iced::Alignment::Center),
            top_fields(app, p),
            bottom_fields(app, p),
        ]
        .spacing(8),
    )
    .padding([10, 16])
    .width(iced::Length::Fill)
    .style(crate::theme::table_head_style(p))
    .into()
}
