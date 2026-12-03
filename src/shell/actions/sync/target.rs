//! Endpoint switch state reset and conflict-triggered full reload handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_frame(
        &mut self,
        now: web_time::Instant,
    ) -> iced::Task<crate::shell::Message> {
        let dt = self
            .last_frame
            .map_or(crate::core::TARGET_FRAME_SECS, |prev| {
                now.duration_since(prev).as_secs_f32()
            });
        self.last_frame = Some(now);
        if dt > 0.001 {
            let instant_fps = (1.0 / dt).clamp(1.0, 240.0);
            self.fps_estimate = self.fps_estimate * 0.85 + instant_fps * 0.15;
        }
        self.gauges.step(dt);
        if self.tab == crate::core::CockpitTab::Factory {
            if self.hud.factory_anim_enabled {
                self.hud.factory_phase_secs = (self.hud.factory_phase_secs + dt).rem_euclid(600.0);
                self.hud.factory_dynamic_cache.clear();
            }
            if crate::core::factory::step_camera_ease(&mut self.hud.factory_camera, dt) {
                self.hud.factory_static_cache.clear();
                self.hud.factory_dynamic_cache.clear();
            }
        }
        let is_running = self.gauges.is_animating()
            || (self.tab == crate::core::CockpitTab::Factory && self.hud.factory_animating());
        if !is_running {
            self.last_frame = None;
        }
        iced::Task::none()
    }

    pub(crate) fn on_switch_endpoint(
        &mut self,
        next_url: String,
    ) -> iced::Task<crate::shell::Message> {
        self.endpoint_gen = self.endpoint_gen.saturating_add(1);
        let ep_gen = self.endpoint_gen;
        self.reset_state_for_endpoint(next_url);
        let url = self.url.clone();
        let mut tasks = Vec::with_capacity(2);
        tasks.push(crate::shell::entry::async_task(
            async move { Box::new(crate::client::fetch_snapshot(&url).await) },
            move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
        ));
        tasks.extend(self.arm_event_stream(ep_gen));
        iced::Task::batch(tasks)
    }

    fn reset_state_for_endpoint(&mut self, next_url: String) {
        self.tick_count = 0;
        self.url = next_url.trim().trim_end_matches('/').to_owned();
        self.pending = None;
        self.conflict_banner = None;
        self.notice = None;
        crate::client::clear_etag_cache();
        self.active_hc_connection = crate::core::HC_ALL_CONNECTION_ID.to_owned();
        self.hc_show_register_form = false;
        self.hc_register_form = crate::core::HcConnectionRegisterForm::default();
        self.detach_rio_session();
        self.work_inspected_key = None;
        self.cairn_inspected = None;
        self.cairn_detail = None;
        self.cairn_detail_loading = false;
        self.cairn_validation = None;
        self.cairn_archived_loaded = false;
        self.cairn_archived_loading = false;
        self.cairn_archived_changes.clear();
        self.cairn_sync_inflight = false;
        self.slurm_cairn_dag_inflight = false;
        self.slurm_cairn_dag_form.last_wave = None;
        self.slurm_selected_job_id = None;
        self.slurm_job_detail = None;
        self.slurm_job_detail_loading = false;
        self.slurm_job_detail_error = None;
        self.egglog_inflight = false;
        self.remediation_preview = None;
        self.live_policy = None;
        self.autoscale_decision = None;
        self.last_watch_rv = 0;
        self.sse_live = false;
        self.sse_listening = false;
        self.loading = true;
        self.snapshot = crate::core::CockpitSnapshot {
            dispatch_state: "connecting".to_owned(),
            ..crate::core::CockpitSnapshot::default()
        };
        self.gauges = crate::core::GaugeAnimator::default();
    }

    pub(crate) fn on_reload_after_conflict(&mut self) -> iced::Task<crate::shell::Message> {
        self.conflict_banner = None;
        self.notice = Some("Reloading latest state from coordinator…".to_owned());
        crate::client::clear_etag_cache();
        let ep_gen = self.endpoint_gen;
        let url = self.url.clone();
        let conn = self.active_hc_connection.clone();
        self.loading = true;
        let mut tasks = Vec::with_capacity(4);
        tasks.push(self.invalidate_cairn_archived_cache());
        tasks.push(crate::shell::entry::async_task(
            async move {
                Box::new(crate::client::fetch_snapshot_for_connection(&url, &conn).await)
            },
            move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
        ));
        if let Some((repo, change_id, is_archived)) = &self.cairn_inspected {
            let detail_url = self.url.clone();
            let detail_repo = repo.clone();
            let detail_id = change_id.clone();
            let map_repo = repo.clone();
            let map_id = change_id.clone();
            let is_detail_archived = *is_archived;
            tasks.push(crate::shell::entry::async_task(
                async move {
                    crate::client::fetch_cairn_detail(
                        &detail_url,
                        &detail_repo,
                        &detail_id,
                        is_detail_archived,
                    )
                    .await
                },
                move |r| {
                    crate::shell::Message::CairnDetailLoaded(
                        ep_gen,
                        map_repo.clone(),
                        map_id.clone(),
                        r,
                    )
                },
            ));
        }
        if let Some(session) = &self.rio_session {
            let ctrl_url = self.url.clone();
            let machine = session.machine.clone();
            let pane_id = session.pane_id.clone();
            tasks.push(crate::shell::entry::async_task(
                async move {
                    crate::client::fetch_pane_control(&ctrl_url, &machine, &pane_id).await
                },
                move |res| crate::shell::Message::PaneControlLoaded(ep_gen, res),
            ));
        }
        iced::Task::batch(tasks)
    }
}
