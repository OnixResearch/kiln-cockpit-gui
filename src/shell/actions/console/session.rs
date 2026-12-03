//! Rio terminal open/detach, pane control lease acquisition/release, and presence handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn open_rio_pane(
        &mut self,
        machine: String,
        pane_id: String,
    ) -> iced::Task<crate::shell::Message> {
        self.rio_session = None;
        let conn = self.active_hc_connection.clone();
        let socket_path = self.active_hc_socket_path();
        let terminal_id = self
            .snapshot
            .pane_meta
            .get(&crate::core::pane_meta_key(&machine, &pane_id))
            .and_then(|m| m.terminal_id.clone());
        let stream_url = crate::client::build_pane_stream_url(
            &self.url,
            &machine,
            &pane_id,
            !self.rio_interactive,
            &conn,
        );
        let auth_header = crate::client::auth_header_value();
        let should_prefer_stream = self.url.starts_with("https://")
            || (!conn.eq_ignore_ascii_case(crate::core::HC_ALL_CONNECTION_ID)
                && socket_path.is_none());
        let session =
            crate::tty::HcRioSession::open_with_transport(crate::tty::OpenTransportSpec {
                machine: &machine,
                pane_id: &pane_id,
                terminal_id: terminal_id.as_deref(),
                is_interactive: self.rio_interactive,
                cols: self.rio_cols,
                rows: self.rio_rows,
                stream_url,
                auth_header,
                prefer_coordinator_stream: should_prefer_stream,
                connection_id: &conn,
                socket_path: socket_path.as_deref(),
            });
        let transport = session.transport;
        let should_capture_http =
            transport == crate::tty::HcTransportKind::HttpSnapshot || session.needs_http_fallback;
        self.rio_focused = self.rio_interactive;
        self.rio_selection_text = None;
        self.rio_cursor_blink_ticks = 0;
        self.pane_control = None;
        self.pane_control_renew_inflight = false;
        self.rio_session = Some(session);

        self.spawn_open_rio_tasks(should_capture_http)
    }

    fn spawn_open_rio_tasks(
        &mut self,
        should_capture_http: bool,
    ) -> iced::Task<crate::shell::Message> {
        let Some((machine, pane_id, conn, transport, target)) =
            self.rio_session.as_ref().map(|s| {
                (
                    s.machine.clone(),
                    s.pane_id.clone(),
                    s.connection_id.clone(),
                    s.transport,
                    s.target_address.clone(),
                )
            })
        else {
            return iced::Task::none();
        };
        let ep_gen = self.endpoint_gen;
        let ctrl_url = self.url.clone();
        let ctrl_machine = machine.clone();
        let ctrl_pane = pane_id.clone();
        let mut tasks = Vec::with_capacity(3);
        tasks.push(crate::shell::entry::async_task(
            async move {
                crate::client::fetch_pane_control(&ctrl_url, &ctrl_machine, &ctrl_pane).await
            },
            move |res| crate::shell::Message::PaneControlLoaded(ep_gen, res),
        ));
        tasks.push(self.presence_heartbeat_task());
        if should_capture_http {
            let url = self.url.clone();
            self.pane_capture_inflight = true;
            self.capture_in_flight = Some((machine.clone(), pane_id.clone()));
            self.notice = Some(format!("Rio HTTP capture {machine}:{pane_id}..."));
            tasks.push(crate::shell::entry::async_task(
                async move { crate::client::capture_pane(&url, &machine, &pane_id, &conn).await },
                move |res| crate::shell::Message::PaneCaptured(ep_gen, false, res),
            ));
        } else {
            self.pane_capture_inflight = false;
            self.capture_in_flight = None;
            let transport_str = transport.badge_label();
            let mode = if self.rio_interactive {
                "INTERACTIVE"
            } else {
                "OBSERVE"
            };
            self.notice = Some(format!("Attached Rio {mode} ({transport_str}) to {target}"));
        }
        iced::Task::batch(tasks)
    }

    pub(crate) fn on_pane_control_loaded(
        &mut self,
        ep_gen: u64,
        res: Result<kiln_fleet_core::wire_types::PaneControlStateDto, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        if let Ok(state) = res
            && let Some(session) = &self.rio_session
            && session.machine == state.machine
            && session.pane_id == state.pane_id
        {
            self.pane_control = Some(state);
        }
        iced::Task::none()
    }

    pub(crate) fn on_acquire_pane_control(
        &mut self,
        is_forced: bool,
    ) -> iced::Task<crate::shell::Message> {
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        let auth = self.caller_auth_context();
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        let witness = match crate::core::prove_pane_control_acquire(
            &auth,
            &kiln_fleet_core::action_witnesses::PaneControlAcquireInput {
                machine: &session.machine,
                pane_id: &session.pane_id,
                current_holder: holder.as_ref(),
                now_ms,
                force: is_forced,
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
        crate::shell::entry::async_task(
            async move { crate::client::acquire_pane_control(&url, &witness, None).await },
            move |res| crate::shell::Message::PaneControlMutated(ep_gen, res),
        )
    }

    pub(crate) fn on_release_pane_control(
        &mut self,
        is_forced: bool,
    ) -> iced::Task<crate::shell::Message> {
        let Some(session) = &self.rio_session else {
            return iced::Task::none();
        };
        let auth = self.caller_auth_context();
        if is_forced && !auth.is_admin() {
            self.notice =
                Some("Insufficient role permission to force-release pane control.".to_owned());
            return iced::Task::none();
        }
        let holder = self.current_pane_control_holder();
        let now_ms = crate::client::unix_now_ms();
        let witness = match crate::core::prove_pane_control_release(
            &auth,
            &session.machine,
            &session.pane_id,
            holder.as_ref(),
            now_ms,
        ) {
            Ok(w) => w,
            Err(block) => {
                self.notice = Some(block.reason());
                return iced::Task::none();
            }
        };
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move { crate::client::release_pane_control(&url, &witness, is_forced).await },
            move |res| crate::shell::Message::PaneControlMutated(ep_gen, res),
        )
    }

    pub(crate) fn on_pane_control_mutated(
        &mut self,
        ep_gen: u64,
        res: Result<kiln_fleet_core::wire_types::PaneControlStateDto, crate::client::MutationError>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        match res {
            Ok(state) => {
                let status_msg = match &state.controller {
                    Some(holder) => {
                        format!("Pane control held by {} (fence {}).", holder, state.fence)
                    }
                    None => format!(
                        "Released pane control on {}:{}.",
                        state.machine, state.pane_id
                    ),
                };
                if let Some(session) = &self.rio_session
                    && session.machine == state.machine
                    && session.pane_id == state.pane_id
                {
                    self.pane_control = Some(state);
                }
                self.conflict_banner = None;
                self.notice = Some(status_msg);
            }
            Err(crate::client::MutationError::Conflict(banner)) => {
                self.notice = None;
                self.conflict_banner = Some(banner);
            }
            Err(crate::client::MutationError::Message(err)) => {
                self.notice = Some(format!("Pane control failed: {err}"));
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_pane_control_auto_renewed(
        &mut self,
        ep_gen: u64,
        machine: String,
        pane_id: String,
        res: Result<kiln_fleet_core::wire_types::PaneControlStateDto, crate::client::MutationError>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        let is_still_attached = self
            .rio_session
            .as_ref()
            .is_some_and(|s| s.machine == machine && s.pane_id == pane_id);
        if is_still_attached {
            self.pane_control_renew_inflight = false;
        }
        match res {
            Ok(state) => {
                if let Some(session) = &self.rio_session
                    && session.machine == state.machine
                    && session.pane_id == state.pane_id
                {
                    self.pane_control = Some(state);
                }
            }
            Err(crate::client::MutationError::Conflict(banner)) => {
                if is_still_attached {
                    self.conflict_banner = Some(banner);
                }
            }
            Err(crate::client::MutationError::Message(_)) => {}
        }
        iced::Task::none()
    }

    pub(crate) fn on_presence_heartbeat_sent(
        &mut self,
        ep_gen: u64,
        res: Result<kiln_fleet_core::wire_types::PresenceEntryDto, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        if let Ok(entry) = res {
            if let Some(existing) = self.snapshot.presence.iter_mut().find(|p| {
                p.principal == entry.principal && p.machine_of_caller == entry.machine_of_caller
            }) {
                *existing = entry;
            } else {
                self.snapshot.presence.push(entry);
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_detach_rio(&mut self) -> iced::Task<crate::shell::Message> {
        let was_attached = self.detach_rio_session();
        if was_attached {
            self.presence_heartbeat_task()
        } else {
            iced::Task::none()
        }
    }
}
