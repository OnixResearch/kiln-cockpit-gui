//! Always-live right-hand Action Deck inspecting the selected Inbox, Pane, Host, Claim, or Work item.

mod detail;
mod ops;

impl crate::shell::CockpitApp {
    pub(super) fn render_action_deck(
        &self,
        p: crate::theme::KilnPalette,
    ) -> iced::Element<'_, crate::shell::Message> {
        let active_focus = self
            .hud
            .deck_focus
            .clone()
            .or_else(|| crate::core::factory::resolve_default_focus(&self.snapshot));

        let (title, target_tab) = match &active_focus {
            Some(crate::core::factory::DeckFocus::Inbox(_)) => {
                ("ACTION · INBOX", crate::core::CockpitTab::Inbox)
            }
            Some(crate::core::factory::DeckFocus::Pane { .. }) => {
                ("ACTION · LIVE PANE", crate::core::CockpitTab::Panes)
            }
            Some(crate::core::factory::DeckFocus::Machine(_)) => {
                ("ACTION · HOST", crate::core::CockpitTab::Machines)
            }
            Some(crate::core::factory::DeckFocus::Claim(_)) => {
                ("ACTION · CLAIM", crate::core::CockpitTab::Claims)
            }
            Some(crate::core::factory::DeckFocus::Work(_)) => {
                ("ACTION · WORK", crate::core::CockpitTab::Work)
            }
            None => ("ACTION DECK", crate::core::CockpitTab::Machines),
        };

        let right = iced::widget::button(
            iced::widget::text("OPEN VIEW ->")
                .font(crate::views::FONT_MONO_BOLD)
                .size(9)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([4, 7])
        .on_press(crate::shell::Message::SelectTab(target_tab))
        .into();

        let header = super::pane_header(p, title, String::new(), right);

        let body = match &active_focus {
            Some(crate::core::factory::DeckFocus::Inbox(id)) => {
                detail::render_inbox_action(self, p, id)
            }
            Some(crate::core::factory::DeckFocus::Pane { machine, pane_id }) => {
                detail::render_pane_action(self, p, machine, pane_id)
            }
            Some(crate::core::factory::DeckFocus::Machine(host)) => {
                ops::render_machine_action(self, p, host)
            }
            Some(crate::core::factory::DeckFocus::Claim(id)) => {
                ops::render_claim_action(self, p, id)
            }
            Some(crate::core::factory::DeckFocus::Work(key)) => {
                ops::render_work_action(self, p, key)
            }
            None => detail::empty_hint(
                p,
                "Select any host, inbox item, pane, claim, or work item.",
            ),
        };

        super::pane_shell(p, header, body)
    }
}
