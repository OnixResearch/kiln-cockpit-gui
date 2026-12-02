//! Cairn lifecycle changes, dynamic project enrollment, and artifact inspector view.

mod board;
mod detail;
mod launch;
mod projects;

impl crate::shell::CockpitApp {
    pub(crate) fn view_cairn(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        iced::widget::column![
            board::render_panel(self, p),
            projects::render_panel(self, p)
        ]
        .spacing(12)
        .into()
    }
}
