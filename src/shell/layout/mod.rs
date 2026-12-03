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
        let shell: iced::Element<'_, crate::shell::Message> =
            if self.tab == crate::core::CockpitTab::Factory {
                self.render_factory_hud(p)
            } else {
                iced::widget::row![self.render_sidebar(p), self.render_workspace(p)]
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill)
                    .into()
            };
        if !(self.hud.palette_open || self.hud.help_open) {
            return shell;
        }
        iced::widget::stack![shell, self.render_overlay(p)]
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .into()
    }
}
