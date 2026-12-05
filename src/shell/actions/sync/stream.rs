//! Live event stream arming: native HTTPS SSE, or a browser `fetch` + `ReadableStream`
//! watch read that falls back to `/v1/watch` polling when the stream closes or errors.

impl crate::shell::CockpitApp {
    /// Arm the live event stream unless one is already listening.
    pub(crate) fn arm_event_stream(
        &mut self,
        ep_gen: u64,
    ) -> Option<iced::Task<crate::shell::Message>> {
        if self.sse_listening {
            return None;
        }
        let task = self.stream_task(ep_gen);
        if task.is_some() {
            self.sse_state = self.sse_state.on_connecting();
        }
        task
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn stream_task(&mut self, ep_gen: u64) -> Option<iced::Task<crate::shell::Message>> {
        if !self.url.starts_with("https://") {
            return None;
        }
        self.sse_listening = true;
        let sse_url = self.url.clone();
        Some(crate::shell::entry::async_task(
            async move { crate::client::wait_next_sse_event(&sse_url).await },
            move |res| crate::shell::Message::SseEventArrived(ep_gen, res),
        ))
    }

    /// Browser stream read: opens `GET /api/cockpit/events` (`fleet_pulse` + `mantle_status` SSE)
    /// when served behind the web console proxy (`/api/fleet`), or `/v1/watch?since=<rv>` when
    /// connected directly to a local `/v1` coordinator.
    #[cfg(target_arch = "wasm32")]
    fn stream_task(&mut self, ep_gen: u64) -> Option<iced::Task<crate::shell::Message>> {
        if self.loading || self.tick_count < self.hud.stream_retry_tick {
            return None;
        }
        if crate::core::api_prefix(&self.url) != "/v1" {
            self.sse_listening = true;
            let url = self.url.clone();
            return Some(crate::shell::entry::async_task(
                async move { crate::client::stream_cockpit_events_chunk(&url).await },
                move |res| crate::shell::Message::CockpitSseChunkArrived(ep_gen, res),
            ));
        }
        let since_rv = self.last_watch_rv.max(self.snapshot.head_rv);
        if since_rv == 0 {
            return None;
        }
        self.sse_listening = true;
        let url = self.url.clone();
        Some(crate::shell::entry::async_task(
            async move { crate::client::stream_watch_sse_line(&url, since_rv).await },
            move |res| crate::shell::Message::SseEventArrived(ep_gen, res),
        ))
    }

    /// Back off browser stream retries after a failure; native SSE retries next tick.
    pub(crate) fn note_stream_failure(&mut self) {
        if cfg!(target_arch = "wasm32") {
            self.hud.stream_retry_tick = self
                .tick_count
                .saturating_add(crate::shell::actions::tactical::panel::STREAM_RETRY_TICKS);
        }
    }
}
