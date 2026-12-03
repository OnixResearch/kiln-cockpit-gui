//! Quick-send, Ctrl-C/Esc, interrupt, clipboard paste, and window-op completion handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_rio_quick_send_submit(&mut self) -> iced::Task<crate::shell::Message> {
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        let auth = self.caller_auth_context();
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        let text_to_send = self.rio_quick_send.clone();
        let with_newline = format!("{text_to_send}\n");
        let witness = match crate::core::prove_pane_window_input(
            &auth,
            &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                machine: &session.machine,
                pane_id: &session.pane_id,
                current_holder: holder.as_ref(),
                now_ms,
                kind: crate::core::PaneInputKind::SendText,
                text: Some(with_newline.as_str()),
            },
        ) {
            Ok(w) => w,
            Err(block) => {
                self.notice = Some(block.reason());
                return iced::Task::none();
            }
        };
        let is_live_pty =
            session.transport == crate::tty::HcTransportKind::LivePty && session.interactive;
        let conn = session.connection_id.clone();
        if is_live_pty {
            if let Some(session_mut) = &mut self.rio_session {
                let mut payload = text_to_send.into_bytes();
                payload.push(b'\r');
                match session_mut.write_pty_bytes(&payload) {
                    Ok(()) => self.rio_quick_send.clear(),
                    Err(err) => self.notice = Some(err),
                }
            }
            return iced::Task::none();
        }
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        let mutation = crate::core::PendingMutation::SendWindowText { witness };
        self.rio_quick_send.clear();
        crate::shell::entry::async_task(
            async move {
                crate::client::execute_mutation_for_connection(&url, &mutation, &conn)
                    .await
                    .map(|o| o.message)
            },
            move |res| crate::shell::Message::RioWindowOpFinished(ep_gen, res),
        )
    }

    pub(crate) fn on_rio_send_ctrl_c(&mut self) -> iced::Task<crate::shell::Message> {
        self.send_rio_named_key("C-c", b"\x03")
    }

    pub(crate) fn on_rio_send_esc(&mut self) -> iced::Task<crate::shell::Message> {
        self.send_rio_named_key("Escape", b"\x1b")
    }

    fn send_rio_named_key(
        &mut self,
        key_name: &str,
        pty_bytes: &[u8],
    ) -> iced::Task<crate::shell::Message> {
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        let auth = self.caller_auth_context();
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        let witness = match crate::core::prove_pane_window_input(
            &auth,
            &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                machine: &session.machine,
                pane_id: &session.pane_id,
                current_holder: holder.as_ref(),
                now_ms,
                kind: crate::core::PaneInputKind::SendKeys,
                text: Some(key_name),
            },
        ) {
            Ok(w) => w,
            Err(block) => {
                self.notice = Some(block.reason());
                return iced::Task::none();
            }
        };
        let is_live_pty =
            session.transport == crate::tty::HcTransportKind::LivePty && session.interactive;
        let conn = session.connection_id.clone();
        if is_live_pty {
            if let Some(session_mut) = &mut self.rio_session
                && let Err(err) = session_mut.write_pty_bytes(pty_bytes)
            {
                self.notice = Some(err);
            }
            return iced::Task::none();
        }
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        let mutation = crate::core::PendingMutation::SendWindowKeys {
            witness,
            keys: vec![key_name.to_owned()],
        };
        crate::shell::entry::async_task(
            async move {
                crate::client::execute_mutation_for_connection(&url, &mutation, &conn)
                    .await
                    .map(|o| o.message)
            },
            move |res| crate::shell::Message::RioWindowOpFinished(ep_gen, res),
        )
    }

    pub(crate) fn on_rio_interrupt_pane(&mut self) -> iced::Task<crate::shell::Message> {
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        let auth = self.caller_auth_context();
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        let witness = match crate::core::prove_pane_window_input(
            &auth,
            &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                machine: &session.machine,
                pane_id: &session.pane_id,
                current_holder: holder.as_ref(),
                now_ms,
                kind: crate::core::PaneInputKind::Interrupt,
                text: None,
            },
        ) {
            Ok(w) => w,
            Err(block) => {
                self.notice = Some(block.reason());
                return iced::Task::none();
            }
        };
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        let conn = session.connection_id.clone();
        let mutation = crate::core::PendingMutation::InterruptWindow { witness };
        crate::shell::entry::async_task(
            async move {
                crate::client::execute_mutation_for_connection(&url, &mutation, &conn)
                    .await
                    .map(|o| o.message)
            },
            move |res| crate::shell::Message::RioWindowOpFinished(ep_gen, res),
        )
    }

    pub(crate) fn on_rio_clipboard_loaded(
        &mut self,
        opt_text: Option<String>,
    ) -> iced::Task<crate::shell::Message> {
        if !self.rio_interactive {
            return iced::Task::none();
        }
        let Some(pasted) = opt_text.filter(|s| !s.is_empty()) else {
            return iced::Task::none();
        };
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        let auth = self.caller_auth_context();
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        let witness = match crate::core::prove_pane_window_input(
            &auth,
            &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                machine: &session.machine,
                pane_id: &session.pane_id,
                current_holder: holder.as_ref(),
                now_ms,
                kind: crate::core::PaneInputKind::Paste,
                text: Some(pasted.as_str()),
            },
        ) {
            Ok(w) => w,
            Err(block) => {
                self.notice = Some(block.reason());
                return iced::Task::none();
            }
        };
        let is_live_pty = session.transport == crate::tty::HcTransportKind::LivePty;
        let conn = session.connection_id.clone();
        if is_live_pty {
            if let Some(session_mut) = &mut self.rio_session
                && let Err(err) = session_mut.write_pty_bytes(pasted.as_bytes())
            {
                self.notice = Some(err);
            }
            return iced::Task::none();
        }
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        let mutation = crate::core::PendingMutation::SendWindowText { witness };
        crate::shell::entry::async_task(
            async move {
                crate::client::execute_mutation_for_connection(&url, &mutation, &conn)
                    .await
                    .map(|o| o.message)
            },
            move |res| crate::shell::Message::RioWindowOpFinished(ep_gen, res),
        )
    }

    pub(crate) fn on_rio_window_op_finished(
        &mut self,
        ep_gen: u64,
        res: Result<String, crate::client::MutationError>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        match res {
            Ok(msg) => {
                self.notice = Some(msg);
                if let Some(session) = &self.rio_session
                    && session.transport == crate::tty::HcTransportKind::HttpSnapshot
                    && !self.pane_capture_inflight
                {
                    let url = self.url.clone();
                    let machine = session.machine.clone();
                    let pane_id = session.pane_id.clone();
                    let conn = session.connection_id.clone();
                    self.pane_capture_inflight = true;
                    return crate::shell::entry::async_task(
                        async move {
                            crate::client::capture_pane(&url, &machine, &pane_id, &conn).await
                        },
                        move |cap_res| crate::shell::Message::PaneCaptured(ep_gen, true, cap_res),
                    );
                }
            }
            Err(crate::client::MutationError::Conflict(banner)) => {
                self.notice = None;
                self.conflict_banner = Some(banner);
            }
            Err(crate::client::MutationError::Message(err)) => {
                self.notice = Some(format!("Window command failed: {err}"));
            }
        }
        iced::Task::none()
    }
}
