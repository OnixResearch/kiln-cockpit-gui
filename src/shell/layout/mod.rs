//! Top-level UI shell layout rendering for `CockpitApp`.

mod alerts;
mod deck;
mod footer;
mod masthead;
mod rail;
mod strip;

impl crate::shell::CockpitApp {
    pub(crate) fn view(&self) -> iced::Element<'_, crate::shell::Message> {
        let p = crate::theme::KilnPalette::for_mode(self.dark_mode);
        let sidebar = self.render_sidebar(p);
        let workspace = self.render_workspace(p);
        iced::widget::row![sidebar, workspace]
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .into()
    }
}
