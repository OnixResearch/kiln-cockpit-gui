//! Tactical keymap: palette modal keys, `Enter` confirm, `Ctrl/⌘K`, and the browser-safe
//! `/`, `?`, and `g`-chord intents shared by native and wasm32 builds.

fn key_name(key: &iced::keyboard::Key) -> &str {
    match key {
        iced::keyboard::Key::Character(ch) => ch.as_str(),
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => "Escape",
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => "Enter",
        _ => "",
    }
}

/// Widget id of the command palette search input (focused when the palette opens).
#[must_use]
pub fn palette_input_id() -> iced::widget::text_input::Id {
    iced::widget::text_input::Id::new("cockpit-palette-input")
}

/// `Ctrl` on Linux/Windows/browsers, `⌘` on macOS (and `⌘` in a macOS browser).
fn is_ctrl_or_cmd(modifiers: iced::keyboard::Modifiers) -> bool {
    modifiers.control() || modifiers.logo()
}

/// Keyboard capture forwarded even when a focused widget consumed it: `Escape` (so the
/// palette closes from its search input) and `Ctrl/⌘K` (so the palette opens from the
/// filter input).
fn is_forwarded_capture(key: &iced::keyboard::Key, modifiers: iced::keyboard::Modifiers) -> bool {
    match key {
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => true,
        iced::keyboard::Key::Character(ch) => {
            is_ctrl_or_cmd(modifiers) && !modifiers.alt() && ch.eq_ignore_ascii_case("k")
        }
        _ => false,
    }
}

/// `iced::event::listen_with` mapper re-delivering widget-captured `Escape` / `Ctrl/⌘K`
/// presses as [`crate::shell::Message::KeyPressed`]; uncaptured keys arrive through
/// `keyboard::on_key_press`, so nothing is delivered twice.
pub(crate) fn captured_hud_key(
    event: iced::Event,
    status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<crate::shell::Message> {
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) = event
    else {
        return None;
    };
    (status == iced::event::Status::Captured && is_forwarded_capture(&key, modifiers))
        .then_some(crate::shell::Message::KeyPressed(key, modifiers))
}

impl crate::shell::CockpitApp {
    /// Handle HUD-level keys; `None` lets the classic desktop shortcuts run.
    pub(crate) fn on_hud_key(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Option<iced::Task<crate::shell::Message>> {
        if self.hud.palette_open {
            return Some(self.on_palette_key(key, modifiers));
        }
        let is_plain = !is_ctrl_or_cmd(modifiers) && !modifiers.alt();
        if is_plain
            && self.pending.is_some()
            && matches!(
                key,
                iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
            )
        {
            self.stage_audit_meta();
            return Some(self.on_confirm_mutation());
        }
        let is_text_surface = matches!(
            self.tab,
            crate::core::CockpitTab::Editor | crate::core::CockpitTab::Egglog
        );
        if is_plain
            && !is_text_surface
            && !self.hud.chord_armed(crate::client::unix_now_ms())
            && let Some(task) = self.on_factory_or_hotbar_key(key)
        {
            return Some(task);
        }
        let event = crate::core::upgrade::WebKeyEvent {
            key: key_name(key),
            ctrl_or_cmd: is_ctrl_or_cmd(modifiers),
            alt: modifiers.alt(),
            shift: modifiers.shift(),
            now_ms: crate::client::unix_now_ms(),
            text_input_focused: is_text_surface,
        };
        match crate::core::upgrade::resolve_web_key_intent(&mut self.hud.chord, &event) {
            crate::core::upgrade::KeyIntent::OpenPalette => Some(self.open_palette()),
            crate::core::upgrade::KeyIntent::ToggleHelp => Some(self.set_none(|s| {
                s.hud.help_open = !s.hud.help_open;
            })),
            crate::core::upgrade::KeyIntent::FocusFilter => Some(iced::widget::text_input::focus(
                crate::shell::entry::filter_input_id(),
            )),
            crate::core::upgrade::KeyIntent::JumpTab(tab) => Some(self.select_tab(tab)),
            crate::core::upgrade::KeyIntent::Escape | crate::core::upgrade::KeyIntent::None => {
                None
            }
        }
    }

    fn on_palette_key(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> iced::Task<crate::shell::Message> {
        match key {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => self.close_palette(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                self.on_palette_move(-1)
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                self.on_palette_move(1)
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
                self.on_palette_execute(self.hud.palette_selected)
            }
            iced::keyboard::Key::Character(ch)
                if is_ctrl_or_cmd(modifiers) && ch.eq_ignore_ascii_case("k") =>
            {
                self.close_palette()
            }
            _ => iced::Task::none(),
        }
    }

    /// Close the help overlay or selected factory entity; `true` when consumed.
    pub(crate) fn unwind_hud_escape(&mut self) -> bool {
        self.hud.chord = crate::core::upgrade::KeyChordState::default();
        if self.hud.help_open {
            self.hud.help_open = false;
            return true;
        }
        if self.tab == crate::core::CockpitTab::Factory && self.hud.factory_selected.is_some() {
            self.hud.factory_selected = None;
            self.hud.factory_static_cache.clear();
            return true;
        }
        false
    }

    fn on_factory_or_hotbar_key(
        &mut self,
        key: &iced::keyboard::Key,
    ) -> Option<iced::Task<crate::shell::Message>> {
        if self.tab == crate::core::CockpitTab::Factory
            && matches!(key, iced::keyboard::Key::Named(iced::keyboard::key::Named::Space))
        {
            return Some(self.on_ui(crate::shell::UiMsg::FactoryToggleAnim));
        }
        let iced::keyboard::Key::Character(ch) = key else {
            return None;
        };
        let s = ch.as_str();
        if matches!(s, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
            && let Ok(slot) = s.parse::<usize>()
            && let Some(target) = self
                .modules
                .enabled_tabs()
                .get(slot.saturating_sub(1))
                .copied()
        {
            return Some(self.select_tab(target));
        }
        if self.tab != crate::core::CockpitTab::Factory {
            return None;
        }
        match s {
            "w" | "W" => Some(self.on_ui(crate::shell::UiMsg::FactoryPan { dx: 0.0, dy: 64.0 })),
            "s" | "S" => Some(self.on_ui(crate::shell::UiMsg::FactoryPan { dx: 0.0, dy: -64.0 })),
            "a" | "A" => Some(self.on_ui(crate::shell::UiMsg::FactoryPan { dx: 64.0, dy: 0.0 })),
            "d" | "D" => Some(self.on_ui(crate::shell::UiMsg::FactoryPan { dx: -64.0, dy: 0.0 })),
            "f" | "F" | "0" => Some(self.on_ui(crate::shell::UiMsg::FactoryFit)),
            _ => None,
        }
    }
}
