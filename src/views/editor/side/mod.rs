//! Right-hand inspector, diagnostics, and live export panels for the blueprint workspace.

pub(super) mod checks;
pub(super) mod output;
pub(super) mod props;

pub(super) fn build_inspector_panel<'a>(
    app: &'a crate::shell::CockpitApp,
    p: crate::theme::KilnPalette,
    diags: &[crate::blueprint::GraphDiagnostic],
) -> iced::Element<'a, crate::shell::Message> {
    iced::widget::column![
        props::build_node_section(app, p),
        checks::build_diagnostics_section(app, p, diags),
        output::build_export_section(app, p),
    ]
    .spacing(10)
    .width(iced::Length::Fill)
    .into()
}
