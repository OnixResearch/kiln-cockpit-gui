//! Frame easing, periodic polling, snapshot ingestion, watch deltas, and SSE events.

impl crate::shell::CockpitApp {
    pub(crate) fn on_tick(&mut self) -> iced::Task<crate::shell::Message> {
        self.tick_count = self.tick_count.saturating_add(1);
        let mut tasks = Vec::with_capacity(6);
        let ep_gen = self.endpoint_gen;
        if let Some(fetch_task) = self.next_tick_snapshot_task(ep_gen) {
            tasks.push(fetch_task);
        }
        tasks.extend(self.arm_event_stream(ep_gen));
        tasks.extend(self.collect_tick_presence_tasks(ep_gen));
        iced::Task::batch(tasks)
    }

    fn next_tick_snapshot_task(
        &mut self,
        ep_gen: u64,
    ) -> Option<iced::Task<crate::shell::Message>> {
        if self.loading {
            return None;
        }
        self.loading = true;
        let url = self.url.clone();
        let conn = self.active_hc_connection.clone();
        let current_rv = self.last_watch_rv.max(self.snapshot.head_rv);
        let is_periodic_full = self
            .tick_count
            .is_multiple_of(crate::shell::entry::FULL_SYNC_EVERY_TICKS);
        if self.sse_live && current_rv > 0 && self.snapshot.observed_at_ms > 0 && !is_periodic_full {
            self.loading = false;
            return None;
        }
        if current_rv > 0 && self.snapshot.observed_at_ms > 0 && !is_periodic_full {
            Some(crate::shell::entry::async_task(
                async move { crate::client::poll_watch_or_resync_for_connection(&url, current_rv, &conn).await },
                move |outcome| crate::shell::Message::WatchChecked(ep_gen, outcome),
            ))
        } else if self.snapshot.observed_at_ms > 0 {
            let prev = self.snapshot.clone();
            Some(crate::shell::entry::async_task(
                async move {
                    crate::client::fetch_snapshot_cached_for_connection(&url, Some(&prev), &conn)
                        .await
                        .map(Box::new)
                },
                move |outcome| crate::shell::Message::SnapshotChecked(ep_gen, outcome),
            ))
        } else {
            Some(crate::shell::entry::async_task(
                async move { Box::new(crate::client::fetch_snapshot_for_connection(&url, &conn).await) },
                move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
            ))
        }
    }

    fn collect_tick_presence_tasks(
        &mut self,
        ep_gen: u64,
    ) -> Vec<iced::Task<crate::shell::Message>> {
        let mut tasks = Vec::with_capacity(3);
        let Some((machine, pane_id)) = self
            .rio_session
            .as_ref()
            .map(|s| (s.machine.clone(), s.pane_id.clone()))
        else {
            if self.cairn_inspected.is_some() && self.tick_count.is_multiple_of(5) {
                tasks.push(self.presence_heartbeat_task());
            }
            return tasks;
        };
        let now_ms = crate::client::unix_now_ms();
        let should_renew = crate::core::should_auto_renew_pane_control(
            self.pane_control.as_ref(),
            self.snapshot.whoami.as_ref(),
            now_ms,
            self.pane_control_renew_inflight,
        );
        if should_renew {
            let auth = self.caller_auth_context();
            let holder = self.current_pane_control_holder();
            if let Ok(witness) = crate::core::prove_pane_control_acquire(
                &auth,
                &kiln_fleet_core::action_witnesses::PaneControlAcquireInput {
                    machine: &machine,
                    pane_id: &pane_id,
                    current_holder: holder.as_ref(),
                    now_ms,
                    force: false,
                },
            ) {
                self.pane_control_renew_inflight = true;
                let url = self.url.clone();
                let map_machine = machine.clone();
                let map_pane = pane_id.clone();
                tasks.push(crate::shell::entry::async_task(
                    async move { crate::client::acquire_pane_control(&url, &witness, None).await },
                    move |res| {
                        crate::shell::Message::PaneControlAutoRenewed(
                            ep_gen,
                            map_machine.clone(),
                            map_pane.clone(),
                            res,
                        )
                    },
                ));
            }
        }
        if self.tick_count.is_multiple_of(3) {
            let url = self.url.clone();
            tasks.push(crate::shell::entry::async_task(
                async move { crate::client::fetch_pane_control(&url, &machine, &pane_id).await },
                move |res| crate::shell::Message::PaneControlLoaded(ep_gen, res),
            ));
            tasks.push(self.presence_heartbeat_task());
        }
        tasks
    }

    pub(crate) fn refresh_now(&mut self) -> iced::Task<crate::shell::Message> {
        let mut tasks = Vec::with_capacity(3);
        let ep_gen = self.endpoint_gen;
        tasks.push(self.invalidate_cairn_archived_cache());
        if !self.loading {
            self.loading = true;
            let url = self.url.clone();
            let conn = self.active_hc_connection.clone();
            tasks.push(crate::shell::entry::async_task(
                async move {
                    Box::new(crate::client::fetch_snapshot_for_connection(&url, &conn).await)
                },
                move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
            ));
        }
        tasks.extend(self.arm_event_stream(ep_gen));
        iced::Task::batch(tasks)
    }

    pub(crate) fn on_snapshot_loaded(
        &mut self,
        ep_gen: u64,
        snap: Box<crate::core::CockpitSnapshot>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.loading = false;
        self.apply_loaded_snapshot(*snap);
        self.reconcile_active_hc_connection()
    }

    pub(crate) fn on_snapshot_checked(
        &mut self,
        ep_gen: u64,
        outcome: crate::core::FetchOutcome<Box<crate::core::CockpitSnapshot>>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.loading = false;
        match outcome {
            crate::core::FetchOutcome::Modified(snap) => {
                self.apply_loaded_snapshot(*snap);
                self.reconcile_active_hc_connection()
            }
            crate::core::FetchOutcome::NotModified => {
                self.snapshot.observed_at_ms = crate::client::unix_now_ms();
                self.snapshot.error = None;
                iced::Task::none()
            }
        }
    }

    pub(crate) fn on_watch_checked(
        &mut self,
        ep_gen: u64,
        outcome: crate::client::WatchStepOutcome,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        match outcome {
            crate::client::WatchStepOutcome::Batch(batch) => {
                let since_rv = self.last_watch_rv.max(self.snapshot.head_rv);
                match crate::core::apply_watch_batch(
                    &mut self.snapshot,
                    since_rv,
                    &batch,
                    crate::client::unix_now_ms(),
                ) {
                    crate::core::DeltaApplyOutcome::Applied {
                        cursor_rv,
                        deltas_applied,
                        ..
                    } => {
                        self.loading = false;
                        self.last_watch_rv = cursor_rv;
                        if deltas_applied > 0 {
                            self.gauges.set_targets(&self.snapshot.machines);
                        }
                        if deltas_applied > 0 || self.tick_count.is_multiple_of(3) {
                            let url = self.url.clone();
                            return crate::shell::entry::async_task(
                                async move { crate::client::fetch_fleet_pulse(&url).await },
                                move |pulse| crate::shell::Message::FleetPulseLoaded(ep_gen, pulse),
                            );
                        }
                        iced::Task::none()
                    }
                    crate::core::DeltaApplyOutcome::FullResyncRequired { .. } => {
                        self.loading = true;
                        let url = self.url.clone();
                        let conn = self.active_hc_connection.clone();
                        crate::shell::entry::async_task(
                            async move {
                                Box::new(
                                    crate::client::fetch_snapshot_for_connection(&url, &conn).await,
                                )
                            },
                            move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
                        )
                    }
                }
            }
            crate::client::WatchStepOutcome::Resynced { reason, snapshot } => {
                self.loading = false;
                self.apply_loaded_snapshot(*snapshot);
                if self.pending.is_none() && self.snapshot.error.is_none() && reason.contains("410")
                {
                    self.notice =
                        Some("Watch cursor expired (410); resynced full snapshot.".to_owned());
                }
                self.reconcile_active_hc_connection()
            }
        }
    }

    pub(crate) fn on_fleet_pulse_loaded(
        &mut self,
        ep_gen: u64,
        pulse: Option<crate::core::FleetPulseSnapshot>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        if let Some(mut next_pulse) = pulse {
            next_pulse.enforce_bounds();
            if next_pulse.observed_at_ms > self.snapshot.observed_at_ms {
                self.snapshot.observed_at_ms = next_pulse.observed_at_ms;
            }
            self.snapshot.fleet_pulse = Some(next_pulse);
        }
        iced::Task::none()
    }

    pub(crate) fn on_sse_event_arrived(
        &mut self,
        ep_gen: u64,
        res: Result<String, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.sse_listening = false;
        let payload = match res {
            Ok(raw) => raw,
            Err(err) => {
                self.sse_state = self.sse_state.on_disconnect();
                self.sse_live = self.sse_state.is_live();
                self.sse_buffer.clear();
                self.note_stream_failure();
                if err.contains("TLS certificate") && self.snapshot.error.is_none() {
                    self.notice = Some(err);
                }
                return iced::Task::none();
            }
        };
        if payload.contains("data:") {
            let mut framed = payload.into_bytes();
            if !framed.ends_with(b"\n\n") {
                framed.extend_from_slice(b"\n\n");
            }
            for event in self.sse_buffer.push_chunk(&framed).into_iter().flatten() {
                crate::sse::apply_cockpit_sse_event(&mut self.snapshot, event);
            }
        }
        self.on_sse_event_ok(ep_gen)
    }

    fn on_sse_event_ok(&mut self, ep_gen: u64) -> iced::Task<crate::shell::Message> {
        let observed_ms = self
            .snapshot
            .last_heartbeat_ms
            .max(crate::client::unix_now_ms());
        self.sse_state = self.sse_state.on_event(observed_ms);
        self.sse_live = self.sse_state.is_live();
        let mut tasks = Vec::with_capacity(2);
        if !self.loading {
            self.loading = true;
            let url = self.url.clone();
            let conn = self.active_hc_connection.clone();
            let current_rv = self.last_watch_rv.max(self.snapshot.head_rv);
            if current_rv > 0 && self.snapshot.observed_at_ms > 0 {
                tasks.push(crate::shell::entry::async_task(
                    async move {
                        crate::client::poll_watch_or_resync_for_connection(&url, current_rv, &conn)
                            .await
                    },
                    move |outcome| crate::shell::Message::WatchChecked(ep_gen, outcome),
                ));
            } else {
                tasks.push(crate::shell::entry::async_task(
                    async move {
                        Box::new(crate::client::fetch_snapshot_for_connection(&url, &conn).await)
                    },
                    move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
                ));
            }
        }
        tasks.extend(self.arm_event_stream(ep_gen));
        iced::Task::batch(tasks)
    }
}
