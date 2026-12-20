//! Shared state-query, snapshot-apply, connection, and presence helpers on `CockpitApp`.

impl crate::shell::CockpitApp {
    pub(crate) fn rio_cursor_blink_on(&self) -> bool {
        self.rio_cursor_blink_ticks < 16
    }

    pub(crate) fn detach_rio_session(&mut self) -> bool {
        let was_attached = self.rio_session.take().is_some();
        self.pane_control = None;
        self.pane_control_renew_inflight = false;
        self.rio_focused = false;
        self.rio_selection_text = None;
        self.rio_cursor_blink_ticks = 0;
        self.pane_capture_inflight = false;
        self.capture_in_flight = None;
        was_attached
    }

    pub(crate) fn apply_loaded_snapshot(&mut self, mut snap: crate::core::CockpitSnapshot) {
        if self.cairn_archived_loaded && !self.cairn_archived_changes.is_empty() {
            snap.cairn_changes = crate::core::merge_active_and_archived_cairn_changes(
                snap.cairn_changes,
                &self.cairn_archived_changes,
            );
        }
        self.last_watch_rv = snap.head_rv;
        self.gauges.set_targets(&snap.machines);
        if let Some(slurm) = &snap.slurm_status
            && !slurm.allowed_partitions.is_empty()
            && !slurm
                .allowed_partitions
                .iter()
                .any(|p| p.eq_ignore_ascii_case(self.slurm_cairn_dag_form.partition.trim()))
            && let Some(preferred) = slurm
                .default_partition
                .as_deref()
                .filter(|dp| {
                    slurm
                        .allowed_partitions
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(dp))
                })
                .or_else(|| slurm.allowed_partitions.first().map(String::as_str))
        {
            self.slurm_cairn_dag_form.partition = preferred.to_owned();
        }
        if snap.rising_tide_matrix.is_none() {
            snap.rising_tide_matrix = self.snapshot.rising_tide_matrix.clone();
        }
        self.snapshot = snap;
    }

    pub(crate) fn trigger_cairn_archived_fetch(&mut self) -> iced::Task<crate::shell::Message> {
        if self.cairn_archived_loading {
            return iced::Task::none();
        }
        self.cairn_archived_loading = true;
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move { crate::client::fetch_archived_cairn_changes(&url).await },
            move |res| crate::shell::Message::CairnArchivedLoaded(ep_gen, res),
        )
    }

    pub(crate) fn invalidate_cairn_archived_cache(&mut self) -> iced::Task<crate::shell::Message> {
        self.cairn_archived_loaded = false;
        self.cairn_archived_changes.clear();
        if self.cairn_stage_filter == crate::core::CairnStageFilter::Archived {
            self.trigger_cairn_archived_fetch()
        } else {
            iced::Task::none()
        }
    }

    pub(crate) fn current_expected_rv(&self) -> Option<u64> {
        let rv = self.last_watch_rv.max(self.snapshot.head_rv);
        (rv > 0).then_some(rv)
    }

    pub(crate) fn current_hc_expected_rv(&self) -> Option<u64> {
        (self.snapshot.hc_connections_rv > 0).then_some(self.snapshot.hc_connections_rv)
    }

    pub(crate) fn active_hc_socket_path(&self) -> Option<String> {
        crate::core::find_hc_connection_profile(
            &self.active_hc_connection,
            &self.snapshot.hc_connections,
        )
        .and_then(|p| p.socket_path.clone())
    }

    pub(crate) fn refresh_panes_for_active_connection(&self) -> iced::Task<crate::shell::Message> {
        let url = self.url.clone();
        let conn = self.active_hc_connection.clone();
        let conn_resp = conn.clone();
        let machines = self.snapshot.machines.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move { crate::client::fetch_panes_for_connection_fresh(&url, &conn, &machines).await },
            move |res| crate::shell::Message::HcWindowsLoaded(ep_gen, conn_resp.clone(), res),
        )
    }

    pub(crate) fn reconcile_active_hc_connection(&mut self) -> iced::Task<crate::shell::Message> {
        let resolved = crate::core::resolve_active_hc_connection(
            &self.active_hc_connection,
            &self.snapshot.hc_connections,
        );
        if resolved.eq_ignore_ascii_case(&self.active_hc_connection) {
            return iced::Task::none();
        }
        self.active_hc_connection = resolved;
        if self.rio_session.is_some() {
            self.detach_rio_session();
        }
        self.notice = Some(
            "Selected hc connection is no longer available; fell back to ALL (FLEET).".to_owned(),
        );
        self.refresh_panes_for_active_connection()
    }

    pub(crate) fn caller_auth_context(&self) -> crate::core::CallerAuthContext<'_> {
        crate::core::CallerAuthContext::from_whoami(
            self.snapshot.whoami.as_ref(),
            crate::core::snapshot_is_connected(&self.snapshot),
        )
    }

    pub(crate) fn current_pane_control_holder(&self) -> Option<crate::core::PaneControlHolder<'_>> {
        let state = self.pane_control.as_ref()?;
        let holder = state
            .controller
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        let expires_ms = state
            .expires_ms
            .unwrap_or(crate::shell::entry::UNBOUNDED_PANE_LEASE_EXPIRY_MS);
        Some(crate::core::PaneControlHolder { holder, expires_ms })
    }

    pub(crate) fn active_actor_label(&self) -> Option<String> {
        crate::core::resolve_actor_label(self.snapshot.whoami.as_ref())
    }

    pub(crate) fn presence_heartbeat_task(&self) -> iced::Task<crate::shell::Message> {
        let active_pane = self
            .rio_session
            .as_ref()
            .map(|s| (s.machine.as_str(), s.pane_id.as_str()));
        let active_cairn = self
            .cairn_inspected
            .as_ref()
            .map(|(r, c, _)| (r.as_str(), c.as_str()));
        let req =
            crate::core::build_presence_heartbeat_request(self.tab, active_pane, active_cairn);
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move { crate::client::send_presence_heartbeat(&url, &req).await },
            move |res| crate::shell::Message::PresenceHeartbeatSent(ep_gen, res),
        )
    }
}
