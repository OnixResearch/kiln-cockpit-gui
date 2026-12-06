//! Node-addition chips, live validation badge, and export format toggles.

pub(super) fn build_export_toggles<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) -> iced::Element<'a, crate::shell::Message> {
    let active_fmt = ed.export_format.normalize_for_domain(ed.domain);
    let mut toggles = iced::widget::row![]
        .spacing(6)
        .align_y(iced::Alignment::Center);
    for fmt in crate::blueprint::ExportFormat::for_domain(ed.domain) {
        toggles = toggles.push(
            iced::widget::button(
                iced::widget::text(fmt.label())
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::action_button_style(p, active_fmt == fmt))
            .padding([6, 8])
            .on_press(crate::shell::Message::EditorSetExportFormat(fmt)),
        );
    }
    toggles.into()
}

pub(super) fn build_node_adder_strip<'a>(
    ed: &'a crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
    err_count: usize,
    warn_count: usize,
) -> iced::Element<'a, crate::shell::Message> {
    let kinds = ed.domain.palette_kinds();
    let mut node_items: Vec<iced::Element<'a, crate::shell::Message>> =
        Vec::with_capacity(kinds.len() + 1);
    node_items.push(
        iced::widget::text("+ ADD NODE")
            .font(crate::views::FONT_MONO_BOLD)
            .size(10)
            .color(p.muted_foreground)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    for kind in kinds {
        node_items.push(
            iced::widget::button(
                iced::widget::text(format!("+ {} {}", kind.badge(), kind.label()))
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 8])
            .on_press(crate::shell::Message::EditorAddNode(kind))
            .into(),
        );
    }
    node_items.extend(super::bar::build_preset_buttons(ed, p));

    let (diag_tone, diag_text) = if err_count > 0 {
        (
            crate::theme::SignalTone::Danger,
            format!("{err_count} ERR · {warn_count} WARN"),
        )
    } else if warn_count > 0 {
        (
            crate::theme::SignalTone::Warning,
            format!("0 ERR · {warn_count} WARN"),
        )
    } else {
        (
            crate::theme::SignalTone::Success,
            "DAG VALID · 0 ERR".to_owned(),
        )
    };

    iced::widget::row![
        crate::views::wrap_row(node_items)
            .spacing(6.0)
            .line_spacing(6.0),
        crate::views::signal_badge(p, diag_tone, diag_text),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .width(iced::Length::Fill)
    .into()
}
