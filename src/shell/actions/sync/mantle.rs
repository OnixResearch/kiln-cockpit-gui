//! Live cockpit SSE chunk ingestion and on-demand Mantle build trigger handlers.

impl crate::shell::CockpitApp {
    /// Ingests an incremental byte chunk from `GET /api/cockpit/events`, applying
    /// decoded [`crate::sse::CockpitSseEvent`] frames in-place and updating
    /// [`crate::sse::SseConnectionState`].
    pub(crate) fn on_cockpit_sse_chunk_arrived(
        &mut self,
        ep_gen: u64,
        res: Result<Vec<u8>, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.sse_listening = false;
        let chunk = match res {
            Ok(bytes) => bytes,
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

        let outcomes = self.sse_buffer.push_chunk(&chunk);
        let mut applied_any = false;
        for outcome in outcomes {
            match outcome {
                Ok(event) => {
                    crate::sse::apply_cockpit_sse_event(&mut self.snapshot, event);
                    let observed_ms = self
                        .snapshot
                        .last_heartbeat_ms
                        .max(self.snapshot.observed_at_ms);
                    self.sse_state = self.sse_state.on_event(observed_ms);
                    applied_any = true;
                }
                Err(parse_err) => {
                    self.notice = Some(format!("SSE frame rejected: {parse_err}"));
                }
            }
        }
        if applied_any {
            self.sse_live = self.sse_state.is_live();
        }
        self.arm_event_stream(ep_gen)
            .unwrap_or_else(iced::Task::none)
    }

    /// Triggers an on-demand Mantle canary build via `POST /api/mantle/canary`.
    pub(crate) fn on_trigger_mantle_canary(&mut self) -> iced::Task<crate::shell::Message> {
        if self.mantle_trigger_inflight {
            return iced::Task::none();
        }
        self.mantle_trigger_inflight = true;
        self.notice = Some("Triggering Mantle canary build…".to_owned());
        let ep_gen = self.endpoint_gen;
        let url = self.url.clone();
        crate::shell::entry::async_task(
            async move { crate::client::trigger_mantle_canary(&url).await },
            move |res| crate::shell::Message::MantleTriggerFinished(ep_gen, res),
        )
    }

    /// Triggers an on-demand Mantle project build via `POST /api/mantle/build`.
    pub(crate) fn on_trigger_mantle_project_build(
        &mut self,
        project: String,
    ) -> iced::Task<crate::shell::Message> {
        let trimmed = project.trim().to_owned();
        if trimmed.is_empty() {
            self.notice = Some("Mantle build requires a non-empty project name.".to_owned());
            return iced::Task::none();
        }
        if self.mantle_trigger_inflight {
            return iced::Task::none();
        }
        self.mantle_trigger_inflight = true;
        self.notice = Some(format!("Triggering Mantle build for `{trimmed}`…"));
        let ep_gen = self.endpoint_gen;
        let url = self.url.clone();
        crate::shell::entry::async_task(
            async move { crate::client::trigger_mantle_project_build(&url, &trimmed).await },
            move |res| crate::shell::Message::MantleTriggerFinished(ep_gen, res),
        )
    }

    /// Completes an in-flight Mantle canary or project build trigger and refreshes
    /// telemetry if the trigger succeeded.
    pub(crate) fn on_mantle_trigger_finished(
        &mut self,
        ep_gen: u64,
        res: Result<String, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.mantle_trigger_inflight = false;
        match res {
            Ok(msg) => {
                self.notice = Some(msg);
                if self.loading {
                    return iced::Task::none();
                }
                self.loading = true;
                let url = self.url.clone();
                let conn = self.active_hc_connection.clone();
                crate::shell::entry::async_task(
                    async move {
                        Box::new(crate::client::fetch_snapshot_for_connection(&url, &conn).await)
                    },
                    move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
                )
            }
            Err(err) => {
                self.notice = Some(format!("Mantle trigger failed: {err}"));
                iced::Task::none()
            }
        }
    }
}
