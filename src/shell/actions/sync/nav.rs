//! Keyboard shortcuts, tab navigation, and module visibility toggles.

impl crate::shell::CockpitApp {
    pub(crate) fn on_key_pressed(
        &mut self,
        key: iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> iced::Task<crate::shell::Message> {
        if self.tab == crate::core::CockpitTab::Panes
            && self.rio_session.is_some()
            && self.rio_interactive
            && self.rio_focused
        {
            return iced::Task::none();
        }
        if let Some(task) = self.on_hud_key(&key, modifiers) {
            return task;
        }
        if matches!(
            key,
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
        ) {
            return self.handle_escape_shortcut();
        }
        let is_cmd_chord = modifiers.command() && !modifiers.alt();
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(
            key,
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab)
        ) && is_cmd_chord
        {
            let target = self.resolve_tab_cycle_target(modifiers.shift());
            return self.select_tab(target);
        }
        if is_cmd_chord && let iced::keyboard::Key::Character(ch) = &key {
            return self.handle_cmd_character_shortcut(ch.as_str(), modifiers.shift());
        }
        let is_plain_key =
            !modifiers.control() && !modifiers.alt() && !modifiers.logo() && !modifiers.shift();
        if is_plain_key
            && !self.hud.palette_open
            && !self.hud.chord_armed(crate::client::unix_now_ms())
            && !self.is_text_entry_active()
            && let iced::keyboard::Key::Character(ch) = &key
            && let Some(task) = self.handle_plain_digit_tab_shortcut(ch.as_str())
        {
            return task;
        }
        iced::Task::none()
    }

    fn is_text_entry_active(&self) -> bool {
        self.tab == crate::core::CockpitTab::Egglog || self.editor_import_open
    }

    fn handle_plain_digit_tab_shortcut(
        &mut self,
        ch: &str,
    ) -> Option<iced::Task<crate::shell::Message>> {
        if !matches!(ch, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") {
            return None;
        }
        let idx = ch.parse::<usize>().ok()?;
        let target = self
            .modules
            .enabled_tabs()
            .get(idx.checked_sub(1)?)
            .copied()?;
        Some(self.select_tab(target))
    }

    fn handle_escape_shortcut(&mut self) -> iced::Task<crate::shell::Message> {
        if self.unwind_hud_escape() {
            return iced::Task::none();
        }
        if self.pending.is_some() {
            self.pending = None;
            self.notice = Some("Cancelled.".to_owned());
        } else if self.mq_eject_confirm_open {
            self.mq_eject_confirm_open = false;
            self.mq_eject_reason.clear();
        } else if self.modules_drawer_open {
            self.modules_drawer_open = false;
        } else if self.hud.expanded_host.is_some() {
            self.hud.expanded_host = None;
        } else if self.hud.expanded_rising_tide_repo.is_some() {
            self.hud.expanded_rising_tide_repo = None;
        } else if self.tab == crate::core::CockpitTab::Editor
            && self.graph_editor.wiring_source().is_some()
        {
            self.graph_editor.cancel_wiring();
        } else if !self.filter.is_empty() {
            self.filter.clear();
        }
        iced::Task::none()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn resolve_tab_cycle_target(&self, is_reverse: bool) -> crate::core::CockpitTab {
        if !is_reverse {
            return self.modules.next_enabled(self.tab);
        }
        let enabled = self.modules.enabled_tabs();
        enabled
            .iter()
            .position(|t| *t == self.tab)
            .and_then(|pos| {
                let prev = if pos == 0 {
                    enabled.len().saturating_sub(1)
                } else {
                    pos - 1
                };
                enabled.get(prev).copied()
            })
            .unwrap_or_else(|| self.modules.next_enabled(self.tab))
    }

    fn handle_cmd_character_shortcut(
        &mut self,
        ch: &str,
        is_shift: bool,
    ) -> iced::Task<crate::shell::Message> {
        match ch {
            #[cfg(not(target_arch = "wasm32"))]
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" if !is_shift => {
                if let Ok(idx) = ch.parse::<usize>()
                    && let Some(target) = self.modules.tab_for_hotkey(idx)
                {
                    return self.select_tab(target);
                }
            }
            "m" | "M" if !is_shift => {
                self.modules_drawer_open = !self.modules_drawer_open;
            }
            #[cfg(not(target_arch = "wasm32"))]
            "r" | "R" if !is_shift => return self.refresh_now(),
            #[cfg(not(target_arch = "wasm32"))]
            "f" | "F"
                if !is_shift
                    && !matches!(
                        self.tab,
                        crate::core::CockpitTab::Egglog | crate::core::CockpitTab::Editor
                    ) =>
            {
                return iced::widget::text_input::focus(crate::shell::entry::filter_input_id());
            }
            "z" | "Z" if self.tab == crate::core::CockpitTab::Editor => {
                if is_shift || ch == "Z" {
                    self.graph_editor.redo();
                } else {
                    self.graph_editor.undo();
                }
            }
            "y" | "Y" if !is_shift && self.tab == crate::core::CockpitTab::Editor => {
                self.graph_editor.redo();
            }
            #[cfg(not(target_arch = "wasm32"))]
            "d" | "D" if !is_shift => {
                self.dark_mode = !self.dark_mode;
            }
            _ => {}
        }
        iced::Task::none()
    }

    pub(crate) fn select_tab(
        &mut self,
        tab: crate::core::CockpitTab,
    ) -> iced::Task<crate::shell::Message> {
        if !self.modules.is_enabled(tab) {
            return iced::Task::none();
        }
        let was_rio_detached = if tab != crate::core::CockpitTab::Panes {
            self.detach_rio_session()
        } else {
            false
        };
        if tab == crate::core::CockpitTab::Egglog && self.egglog_editor.is_none() {
            self.egglog_editor = Some(iced::widget::text_editor::Content::with_text(
                crate::core::SAMPLE_EGGLOG_WORKFLOW,
            ));
        }
        self.tab = tab;
        let mut tasks = Vec::with_capacity(2);
        if was_rio_detached {
            tasks.push(self.presence_heartbeat_task());
        }
        if tab == crate::core::CockpitTab::Cairn
            && self.snapshot.projects.is_empty()
            && self.snapshot.cairn_changes.is_empty()
            && !self.loading
        {
            tasks.push(self.refresh_now());
        }
        iced::Task::batch(tasks)
    }

    pub(crate) fn on_toggle_module(
        &mut self,
        tab: crate::core::CockpitTab,
    ) -> iced::Task<crate::shell::Message> {
        if !self.modules.toggle(tab) {
            self.notice = Some("At least one cockpit module must remain enabled.".to_owned());
            return iced::Task::none();
        }
        if tab == crate::core::CockpitTab::Egglog {
            if self.modules.is_enabled(crate::core::CockpitTab::Egglog) {
                self.egglog_editor.get_or_insert_with(|| {
                    iced::widget::text_editor::Content::with_text(
                        crate::core::SAMPLE_EGGLOG_WORKFLOW,
                    )
                });
            } else {
                self.egglog_editor = None;
                self.egglog_output = None;
                self.egglog_inflight = false;
            }
        }
        let next_tab = self.modules.ensure_active_tab(self.tab);
        if next_tab != self.tab {
            if self.tab == crate::core::CockpitTab::Panes {
                self.detach_rio_session();
            }
            self.tab = next_tab;
        }
        crate::shell::entry::save_persisted_modules(&self.modules);
        let verb = if self.modules.is_enabled(tab) {
            "Enabled"
        } else {
            "Disabled"
        };
        self.notice = Some(format!("{verb} {} module.", crate::core::tab_label(tab)));
        iced::Task::none()
    }

    pub(crate) fn on_reset_modules_default(&mut self) -> iced::Task<crate::shell::Message> {
        self.modules = crate::core::CockpitModuleConfig::default();
        self.egglog_editor = None;
        self.egglog_output = None;
        self.egglog_inflight = false;
        let next_tab = self.modules.ensure_active_tab(self.tab);
        if next_tab != self.tab {
            if self.tab == crate::core::CockpitTab::Panes {
                self.detach_rio_session();
            }
            self.tab = next_tab;
        }
        crate::shell::entry::save_persisted_modules(&self.modules);
        self.notice = Some("Reset cockpit modules to defaults (Egglog Verifier off).".to_owned());
        iced::Task::none()
    }
}
