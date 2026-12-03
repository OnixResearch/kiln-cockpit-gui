//! Full-bleed NASA-1975 Factorio/Mindustry Spatial Factory Floor & 4-perimeter tactical HUD.

mod alerts;
mod hotbar;
mod inspect;
mod paint;
mod stage;
mod topbar;

impl crate::shell::CockpitApp {
    /// Full-viewport spatial factory floor: zero-scroll GPU schematic canvas framed by
    /// the top resource ribbon, Factorio alert strip, docked right context inspector,
    /// and bottom `1-9` tactical hotbar.
    pub(crate) fn render_factory_hud(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let now_ms = crate::client::unix_now_ms();
        let scene = crate::core::factory::build_scene(&self.snapshot, &self.hud.telemetry, now_ms);
        let alert_tiles =
            crate::core::factory::build_alert_tiles(&self.snapshot, &self.hud.telemetry, now_ms);

        let mut root = iced::widget::column![self.render_factory_topbar(p)]
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);

        if let Some(tray) = self.render_banner_tray(p) {
            root = root.push(
                iced::widget::container(tray)
                    .padding([6, 12])
                    .width(iced::Length::Fill),
            );
        }

        if !alert_tiles.is_empty() {
            root = root.push(
                iced::widget::container(alerts::render_alert_stack(p, &alert_tiles))
                    .padding([5, 12])
                    .width(iced::Length::Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .style(crate::theme::table_head_style(p)),
            );
            root = root.push(
                iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            );
        }

        let mut arena = iced::widget::row![self.render_factory_canvas(p, scene)]
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);

        if let Some(entity) = &self.hud.factory_selected {
            arena = arena
                .push(iced::widget::vertical_rule(1).style(crate::theme::hairline_rule_style(p)))
                .push(self.render_factory_inspector(p, entity, now_ms));
        }

        root = root
            .push(arena)
            .push(iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)))
            .push(self.render_factory_hotbar(p));

        iced::widget::container(root)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(crate::theme::canvas_style(p))
            .into()
    }
}
