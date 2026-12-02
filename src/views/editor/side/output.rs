//! Live export preview terminal and JSON import controls.

pub(super) fn build_export_section<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let ed = &app.graph_editor;
    let export_title = export_section_title(ed.domain, ed.export_format);
    let active_fmt = ed.export_format.normalize_for_domain(ed.domain);

    let mut export_body = iced::widget::column![
        crate::views::wrap_row(build_export_actions(app, p))
            .spacing(6.0)
            .line_spacing(4.0),
    ]
    .spacing(8);

    if app.editor_import_open {
        export_body = export_body.push(build_import_row(app, p));
    }
    export_body = export_body.push(build_preview_terminal(ed.render_export_preview()));

    iced::widget::column![
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        crate::views::panel_header(p, export_title, active_fmt.label()),
        iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
        iced::widget::container(export_body).padding([10, 12]),
    ]
    .width(iced::Length::Fill)
    .into()
}

fn export_section_title(
    domain: crate::blueprint::EditorDomain,
    format: crate::blueprint::ExportFormat,
) -> &'static str {
    match (domain, format) {
        (crate::blueprint::EditorDomain::Lattice, crate::blueprint::ExportFormat::Json) => {
            "LATTICE WORKFLOW JSON"
        }
        (
            crate::blueprint::EditorDomain::Lattice,
            crate::blueprint::ExportFormat::Nickel | crate::blueprint::ExportFormat::Markdown,
        ) => "LATTICE NICKEL (.NCL)",
        (crate::blueprint::EditorDomain::Cairn, crate::blueprint::ExportFormat::Json) => {
            "CAIRN GRAPH JSON"
        }
        (
            crate::blueprint::EditorDomain::Cairn,
            crate::blueprint::ExportFormat::Markdown | crate::blueprint::ExportFormat::Nickel,
        ) => "CAIRN MARKDOWN (PROPOSAL / TASKS)",
    }
}

fn build_export_actions<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> Vec<iced::Element<'a, crate::shell::Message>> {
    vec![
        iced::widget::button(
            iced::widget::text("COPY")
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 8])
        .on_press(crate::shell::Message::EditorCopyExport)
        .into(),
        iced::widget::button(
            iced::widget::text("SAVE FILE")
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([4, 8])
        .on_press(crate::shell::Message::EditorSaveExport)
        .into(),
        iced::widget::button(
            iced::widget::text(if app.editor_import_open {
                "HIDE IMPORT"
            } else {
                "IMPORT JSON"
            })
            .font(crate::views::FONT_MONO_BOLD)
            .size(9)
            .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::action_button_style(p, app.editor_import_open))
        .padding([4, 8])
        .on_press(crate::shell::Message::EditorToggleImportBox)
        .into(),
    ]
}

fn build_import_row<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::row![
        iced::widget::text_input("Paste Lattice or Cairn JSON…", &app.editor_import_draft)
            .style(crate::theme::input_style(p))
            .on_input(crate::shell::Message::EditorImportDraftChanged)
            .padding([5, 8])
            .size(10)
            .width(iced::Length::Fill),
        iced::widget::button(
            iced::widget::text("APPLY")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::primary_button_style(p))
        .padding([5, 9])
        .on_press_maybe(
            (!app.editor_import_draft.trim().is_empty())
                .then_some(crate::shell::Message::EditorApplyImportJson),
        ),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}

fn build_preview_terminal<'a>(preview: String) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::container(
        iced::widget::scrollable(
            iced::widget::container(
                iced::widget::text(preview)
                    .font(crate::views::FONT_MONO)
                    .size(10)
                    .color(crate::theme::EDITOR_FG)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(iced::Length::Fill),
            )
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
                .width(4)
                .scroller_width(4)
                .spacing(2),
        ))
        .style(crate::theme::sidebar_scrollable_style())
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(210.0)),
    )
    .padding(10)
    .width(iced::Length::Fill)
    .style(crate::theme::terminal_panel_style())
    .into()
}
