//! Task progress checklist and live gate validation box for Cairn inspector.

fn task_rows<'a>(
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> iced::widget::Column<'a, crate::shell::Message> {
    let mut col = iced::widget::column![].spacing(5).width(iced::Length::Fill);
    if detail.task_items.is_empty() {
        return col.push(
            iced::widget::text("No task checklist items parsed from tasks.md.")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
        );
    }
    for item in &detail.task_items {
        let mark = if item.done { "[x]" } else { "[ ]" };
        let mark_color = if item.done {
            p.success
        } else {
            p.muted_foreground
        };
        col = col.push(
            iced::widget::row![
                iced::widget::text(mark)
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(11)
                    .color(mark_color)
                    .wrapping(iced::widget::text::Wrapping::None),
                iced::widget::text(&item.text)
                    .font(crate::views::FONT_SANS)
                    .size(12)
                    .color(p.foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Start)
            .width(iced::Length::Fill),
        );
    }
    col
}

pub(super) fn task_checklist<'a>(
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> iced::Element<'a, crate::shell::Message> {
    let items_col = task_rows(p, detail);
    let body: iced::Element<'a, crate::shell::Message> = if detail.task_items.len() > 6 {
        iced::widget::scrollable(
            iced::widget::container(items_col)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 10.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .width(iced::Length::Fill),
        )
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(5)
                .scroller_width(5)
                .spacing(3),
        ))
        .style(crate::theme::scrollable_style(p))
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(200.0))
        .into()
    } else {
        items_col.into()
    };
    iced::widget::column![
        iced::widget::text(format!(
            "TASK PROGRESS CHECKLIST ({} ITEMS)",
            detail.task_items.len()
        ))
        .font(crate::views::FONT_MONO_BOLD)
        .size(10)
        .color(p.muted_foreground),
        body,
    ]
    .spacing(6)
    .into()
}

fn append_validation_result<'a>(
    mut col: iced::widget::Column<'a, crate::shell::Message>,
    p: crate::theme::KilnPalette,
    val: &'a crate::core::CairnValidationResultView,
) -> iced::widget::Column<'a, crate::shell::Message> {
    let (tone, badge) = if val.passed {
        (crate::theme::SignalTone::Success, "GATES PASSED")
    } else {
        (crate::theme::SignalTone::Danger, "GATES FAILED")
    };
    col = col.push(
        iced::widget::row![
            crate::views::signal_badge(p, tone, badge.to_owned()),
            iced::widget::text(format!(
                "STAGE: {}  ·  TASKS: {}/{}",
                val.stage.to_uppercase(),
                val.task_done,
                val.task_total,
            ))
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.foreground),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center),
    );
    for err in &val.errors {
        col = col.push(
            iced::widget::text(format!("ERR   {err}"))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.danger),
        );
    }
    for warn in &val.warnings {
        col = col.push(
            iced::widget::text(format!("WARN  {warn}"))
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.warning),
        );
    }
    col
}

pub(super) fn validation_box<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    detail: &'a crate::core::CairnChangeDetailView,
) -> iced::Element<'a, crate::shell::Message> {
    let can_validate = app
        .prove_cairn_validate_target(&detail.repository, &detail.change_id, Some(detail.archived))
        .is_ok();
    let mut col = iced::widget::column![
        iced::widget::row![
            iced::widget::text("GATE VALIDATION")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground),
            iced::widget::horizontal_space(),
            iced::widget::button(
                iced::widget::text("VALIDATE GATES")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 11])
            .on_press_maybe(can_validate.then(|| {
                crate::shell::Message::ValidateCairnNow(
                    detail.repository.clone(),
                    detail.change_id.clone(),
                )
            })),
        ]
        .align_y(iced::Alignment::Center),
    ]
    .spacing(6);

    if let Some(val) = app
        .cairn_validation
        .as_ref()
        .filter(|v| v.repository == detail.repository && v.change_id == detail.change_id)
    {
        col = append_validation_result(col, p, val);
    } else {
        col = col.push(
            iced::widget::text(
                "Click VALIDATE GATES to verify proposal, design, tasks, and spec deltas.",
            )
            .font(crate::views::FONT_MONO)
            .size(11)
            .color(p.muted_foreground),
        );
    }

    iced::widget::container(col)
        .padding([8, 12])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}
