//! Rio PTY event draining, canvas actions, mode toggle, and HTTP capture polling.

impl crate::shell::CockpitApp {
    pub(crate) fn on_rio_pty_tick(&mut self) -> iced::Task<crate::shell::Message> {
        if self.rio_interactive && self.rio_focused {
            self.rio_cursor_blink_ticks = self.rio_cursor_blink_ticks.wrapping_add(1) % 32;
        } else {
            self.rio_cursor_blink_ticks = 0;
        }
        let mut trigger_http_fallback: Option<(String, String, String)> = None;
        if let Some(session) = &mut self.rio_session {
            session.drain_pty_events();
            if session.needs_http_fallback && !self.pane_capture_inflight {
                session.needs_http_fallback = false;
                trigger_http_fallback = Some((
                    session.machine.clone(),
                    session.pane_id.clone(),
                    session.connection_id.clone(),
                ));
            }
        }
        if let Some((machine, pane_id, conn)) = trigger_http_fallback {
            let url = self.url.clone();
            let ep_gen = self.endpoint_gen;
            self.pane_capture_inflight = true;
            self.capture_in_flight = Some((machine.clone(), pane_id.clone()));
            return crate::shell::entry::async_task(
                async move { crate::client::capture_pane(&url, &machine, &pane_id, &conn).await },
                move |res| crate::shell::Message::PaneCaptured(ep_gen, false, res),
            );
        }
        iced::Task::none()
    }

    pub(crate) fn on_rio_action(
        &mut self,
        action: crate::tty::RioTerminalAction,
    ) -> iced::Task<crate::shell::Message> {
        match action {
            crate::tty::RioTerminalAction::FocusChanged(is_focused) => {
                self.rio_focused = is_focused;
                if is_focused {
                    self.rio_cursor_blink_ticks = 0;
                }
                iced::Task::none()
            }
            crate::tty::RioTerminalAction::Resized { cols, rows } => {
                self.rio_cols = cols;
                self.rio_rows = rows;
                if let Some(session) = &mut self.rio_session {
                    session.resize(cols, rows);
                }
                iced::Task::none()
            }
            crate::tty::RioTerminalAction::ScrollLines(delta) => {
                if let Some(session) = &mut self.rio_session {
                    session.scroll(delta);
                }
                iced::Task::none()
            }
            crate::tty::RioTerminalAction::ScrollToBottom => {
                if let Some(session) = &mut self.rio_session {
                    session.scroll_to_bottom();
                }
                iced::Task::none()
            }
            crate::tty::RioTerminalAction::SelectionChanged(selected) => {
                self.rio_selection_text = selected;
                iced::Task::none()
            }
            crate::tty::RioTerminalAction::CopyRequested(selected) => {
                self.on_rio_copy_requested(selected)
            }
            crate::tty::RioTerminalAction::PasteRequested => self.on_rio_paste_requested(),
            crate::tty::RioTerminalAction::KeyInput(bytes) => self.on_rio_key_input(bytes),
        }
    }

    pub(crate) fn on_rio_copy_requested(
        &mut self,
        selected: Option<String>,
    ) -> iced::Task<crate::shell::Message> {
        let text = selected
            .or_else(|| self.rio_selection_text.clone())
            .or_else(|| {
                self.rio_session
                    .as_ref()
                    .map(|s| s.grid.plain_text())
                    .filter(|t| !t.is_empty())
            });
        if let Some(content) = text {
            self.notice = Some(format!(
                "Copied {} byte(s) from Rio terminal to clipboard.",
                content.len()
            ));
            iced::clipboard::write(content)
        } else {
            self.notice = Some("Rio terminal viewport is empty; nothing to copy.".to_owned());
            iced::Task::none()
        }
    }

    fn on_rio_paste_requested(&mut self) -> iced::Task<crate::shell::Message> {
        if !self.rio_interactive {
            return iced::Task::none();
        }
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        let auth = self.caller_auth_context();
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        if let Err(block) = crate::core::prove_pane_window_input(
            &auth,
            &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                machine: &session.machine,
                pane_id: &session.pane_id,
                current_holder: holder.as_ref(),
                now_ms,
                kind: crate::core::PaneInputKind::Paste,
                text: Some("x"),
            },
        ) {
            self.notice = Some(block.reason());
            return iced::Task::none();
        }
        iced::clipboard::read().map(crate::shell::Message::RioClipboardLoaded)
    }

    pub(crate) fn on_toggle_rio_mode(&mut self) -> iced::Task<crate::shell::Message> {
        if !self.rio_interactive
            && !self
                .caller_auth_context()
                .permits_action(crate::core::ApiTokenAction::PaneControl)
        {
            self.notice = Some(
                "Read-only token: interactive terminal control requires operator role.".to_owned(),
            );
            return iced::Task::none();
        }
        self.rio_interactive = !self.rio_interactive;
        let Some(prev) = self.rio_session.take() else {
            return iced::Task::none();
        };
        let machine = prev.machine.clone();
        let pane_id = prev.pane_id.clone();
        drop(prev);
        self.open_rio_pane(machine, pane_id)
    }

    pub(crate) fn on_capture_poll_tick(&mut self) -> iced::Task<crate::shell::Message> {
        if self.tab != crate::core::CockpitTab::Panes
            || !self.pane_capture_live
            || self.pane_capture_inflight
        {
            return iced::Task::none();
        }
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        if session.transport != crate::tty::HcTransportKind::HttpSnapshot {
            return iced::Task::none();
        }
        let url = self.url.clone();
        let machine = session.machine.clone();
        let pane_id = session.pane_id.clone();
        let conn = session.connection_id.clone();
        let ep_gen = self.endpoint_gen;
        self.pane_capture_inflight = true;
        crate::shell::entry::async_task(
            async move { crate::client::capture_pane(&url, &machine, &pane_id, &conn).await },
            move |res| crate::shell::Message::PaneCaptured(ep_gen, true, res),
        )
    }

    pub(crate) fn on_pane_captured(
        &mut self,
        ep_gen: u64,
        is_poll: bool,
        res: Result<crate::client::PaneCaptureResult, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.capture_in_flight = None;
        self.pane_capture_inflight = false;
        match res {
            Ok(cap) => {
                if let Some(session) = &mut self.rio_session
                    && session.machine == cap.machine
                    && session.pane_id == cap.pane_id
                {
                    session.apply_http_snapshot(crate::tty::HttpSnapshotUpdate {
                        text: &cap.text,
                        columns: cap.columns,
                        rows: cap.rows,
                        osc_summary: cap.osc_summary.clone(),
                        is_truncated: cap.truncated,
                        format: cap.format.clone(),
                    });
                    if !is_poll {
                        self.notice = Some(format!("Loaded Rio HTTP snapshot {}", cap.label));
                    }
                }
            }
            Err(err) => {
                if !is_poll {
                    self.notice = Some(format!("Capture failed: {err}"));
                }
            }
        }
        iced::Task::none()
    }
}
