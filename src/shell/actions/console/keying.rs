//! Interactive Rio terminal keystroke proving and forwarding.

impl crate::shell::CockpitApp {
    pub(crate) fn on_rio_key_input(&mut self, bytes: Vec<u8>) -> iced::Task<crate::shell::Message> {
        if !self.rio_interactive {
            return iced::Task::none();
        }
        let Some((machine, pane_id, conn, is_live_pty)) = self.rio_session.as_ref().map(|s| {
            (
                s.machine.clone(),
                s.pane_id.clone(),
                s.connection_id.clone(),
                s.transport == crate::tty::HcTransportKind::LivePty,
            )
        }) else {
            return iced::Task::none();
        };
        let op = crate::core::map_vt_bytes_to_window_op(&bytes);
        let Some(witness) = self.prove_rio_key_op(&machine, &pane_id, is_live_pty, op.as_ref())
        else {
            return iced::Task::none();
        };
        self.rio_cursor_blink_ticks = 0;
        if let Some(session_mut) = &mut self.rio_session {
            if session_mut.display_offset > 0 {
                session_mut.scroll_to_bottom();
            }
            if is_live_pty {
                if let Err(err) = session_mut.write_pty_bytes(&bytes) {
                    self.notice = Some(err);
                }
                return iced::Task::none();
            }
        }
        let mutation = match op {
            Some(crate::core::WindowKeyOrText::Interrupt) => {
                crate::core::PendingMutation::InterruptWindow { witness }
            }
            Some(crate::core::WindowKeyOrText::Keys(keys)) => {
                crate::core::PendingMutation::SendWindowKeys { witness, keys }
            }
            Some(crate::core::WindowKeyOrText::SendText(_)) => {
                crate::core::PendingMutation::SendWindowText { witness }
            }
            None => return iced::Task::none(),
        };
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move {
                crate::client::execute_mutation_for_connection(&url, &mutation, &conn)
                    .await
                    .map(|o| o.message)
            },
            move |res| crate::shell::Message::RioWindowOpFinished(ep_gen, res),
        )
    }

    fn prove_rio_key_op(
        &mut self,
        machine: &str,
        pane_id: &str,
        is_live_pty: bool,
        op: Option<&crate::core::WindowKeyOrText>,
    ) -> Option<crate::core::VerifiedPaneWindowInput> {
        let auth = self.caller_auth_context();
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        let witness_result = match op {
            Some(crate::core::WindowKeyOrText::Interrupt) => crate::core::prove_pane_window_input(
                &auth,
                &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                    machine,
                    pane_id,
                    current_holder: holder.as_ref(),
                    now_ms,
                    kind: crate::core::PaneInputKind::Interrupt,
                    text: None,
                },
            ),
            Some(crate::core::WindowKeyOrText::Keys(keys)) => {
                let joined = keys.join(" ");
                crate::core::prove_pane_window_input(
                    &auth,
                    &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                        machine,
                        pane_id,
                        current_holder: holder.as_ref(),
                        now_ms,
                        kind: crate::core::PaneInputKind::SendKeys,
                        text: Some(joined.as_str()),
                    },
                )
            }
            Some(crate::core::WindowKeyOrText::SendText(text)) => {
                crate::core::prove_pane_window_input(
                    &auth,
                    &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                        machine,
                        pane_id,
                        current_holder: holder.as_ref(),
                        now_ms,
                        kind: crate::core::PaneInputKind::SendText,
                        text: Some(text.as_str()),
                    },
                )
            }
            None if is_live_pty => crate::core::prove_pane_window_input(
                &auth,
                &kiln_fleet_core::action_witnesses::PaneWindowInputSpec {
                    machine,
                    pane_id,
                    current_holder: holder.as_ref(),
                    now_ms,
                    kind: crate::core::PaneInputKind::Interrupt,
                    text: None,
                },
            ),
            None => return None,
        };
        match witness_result {
            Ok(w) => Some(w),
            Err(block) => {
                self.notice = Some(block.reason());
                None
            }
        }
    }
}
