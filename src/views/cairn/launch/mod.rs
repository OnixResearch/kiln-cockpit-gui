//! Slurm agent DAG panel for Cairn changes.

mod footer;
pub(super) mod receipt;
pub(super) mod selectors;

fn header_row<'a>(p: crate::theme::KilnPalette) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text("SLURM AGENT DAG LAUNCHER")
            .font(crate::views::FONT_MONO_BOLD)
            .size(11)
            .color(p.foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::horizontal_space(),
        iced::widget::text("POST /v1/slurm/cairn-dag/launch")
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .align_y(iced::Alignment::Center)
    .into()
}

fn input_row(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.slurm_cairn_dag_form;
    let root_input_val = form.root_change_id.as_deref().unwrap_or("");
    iced::widget::row![
        iced::widget::text("REPO:")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::text_input("owner/repo", &form.repository)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::SlurmCairnDagRepoSelected)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::FillPortion(2)),
        iced::widget::text("ROOT:")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None),
        iced::widget::text_input("all ready (or change-id)", root_input_val)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::SlurmCairnDagRootInputChanged)
            .padding([5, 8])
            .size(11)
            .width(iced::Length::FillPortion(2)),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

pub(super) fn render_panel(
    app: &crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'_, crate::shell::Message> {
    let form = &app.slurm_cairn_dag_form;
    let mut panel_col = iced::widget::column![
        header_row(p),
        input_row(app, p),
        selectors::repo_chips(app, p),
        selectors::root_chips(app, p),
        selectors::config_chips(app, p),
        footer::render_bar(app, p),
    ]
    .spacing(8);

    if let Some(wave) = &form.last_wave {
        panel_col = panel_col
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(receipt::render_wave(p, wave));
    }

    iced::widget::container(panel_col)
        .padding([10, 16])
        .width(iced::Length::Fill)
        .style(crate::theme::table_head_style(p))
        .into()
}
