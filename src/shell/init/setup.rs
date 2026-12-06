//! Startup constructor, window title, theme, and demand-driven subscriptions.

impl crate::shell::CockpitApp {
    pub(crate) fn new(
        url: String,
        modules: crate::core::CockpitModuleConfig,
        initial_tab: crate::core::CockpitTab,
    ) -> (Self, iced::Task<crate::shell::Message>) {
        let url = url.trim().trim_end_matches('/').to_owned();
        let initial_url = url.clone();
        let should_start_sse = cfg!(not(target_arch = "wasm32")) && url.starts_with("https://");
        let ep_gen = 1u64;
        let mut app =
            Self::build_initial_state(url.clone(), ep_gen, modules, initial_tab, should_start_sse);
        let route_task = crate::shell::webnav::read_initial_browser_route()
            .map_or_else(iced::Task::none, |route| app.apply_route(route));
        let fetch_task = crate::shell::entry::async_task(
            async move { Box::new(crate::client::fetch_snapshot(&initial_url).await) },
            move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
        );
        let initial_task = if should_start_sse {
            let sse_url = url;
            iced::Task::batch([
                fetch_task,
                crate::shell::entry::async_task(
                    async move { crate::client::wait_next_sse_event(&sse_url).await },
                    move |res| crate::shell::Message::SseEventArrived(ep_gen, res),
                ),
            ])
        } else {
            fetch_task
        };
        (app, iced::Task::batch([initial_task, route_task]))
    }

    fn build_initial_state(
        url: String,
        ep_gen: u64,
        modules: crate::core::CockpitModuleConfig,
        initial_tab: crate::core::CockpitTab,
        should_start_sse: bool,
    ) -> Self {
        let tab = modules.ensure_active_tab(initial_tab);
        let egglog_editor = modules
            .is_enabled(crate::core::CockpitTab::Egglog)
            .then(|| {
                iced::widget::text_editor::Content::with_text(crate::core::SAMPLE_EGGLOG_WORKFLOW)
            });
        Self {
            url,
            endpoint_gen: ep_gen,
            tick_count: 0,
            modules,
            modules_drawer_open: false,
            tab,
            dark_mode: false,
            filter: String::new(),
            nudge_text: crate::core::DEFAULT_NUDGE_TEMPLATE.to_owned(),
            finalizer_reason: crate::core::DEFAULT_FORCE_CLEAR_REASON.to_owned(),
            last_watch_rv: 0,
            sse_live: false,
            sse_listening: should_start_sse,
            sse_state: if should_start_sse {
                crate::sse::SseConnectionState::Connecting
            } else {
                crate::sse::SseConnectionState::Disconnected
            },
            sse_buffer: crate::sse::SseStreamBuffer::new(),
            mantle_trigger_inflight: false,
            snapshot: crate::core::CockpitSnapshot {
                dispatch_state: "connecting".to_owned(),
                ..crate::core::CockpitSnapshot::default()
            },
            gauges: crate::core::GaugeAnimator::default(),
            last_frame: None,
            fps_estimate: 60.0,
            pending: None,
            conflict_banner: None,
            notice: None,
            loading: true,
            active_hc_connection: crate::core::HC_ALL_CONNECTION_ID.to_owned(),
            hc_show_register_form: false,
            hc_register_form: crate::core::HcConnectionRegisterForm::default(),
            rio_session: None,
            pane_control: None,
            pane_control_renew_inflight: false,
            rio_focused: false,
            rio_interactive: false,
            rio_selection_text: None,
            rio_cursor_blink_ticks: 0,
            rio_quick_send: String::new(),
            rio_cols: crate::shell::entry::RIO_DEFAULT_COLS,
            rio_rows: crate::shell::entry::RIO_DEFAULT_ROWS,
            pane_capture_live: true,
            pane_capture_inflight: false,
            capture_in_flight: None,
            claim_renew_session_input: String::new(),
            work_status_filter: crate::core::WorkStatusFilter::All,
            work_repo_filter: None,
            work_mine_only: false,
            work_sort_mode: crate::core::WorkSortMode::Priority,
            work_show_admit_form: false,
            work_admit_form: crate::core::WorkAdmitForm::default(),
            work_inspected_key: None,
            work_show_all: false,
            mq_filter: crate::core::MergeQueueFilter::All,
            mq_selected_pr: None,
            mq_pause_reason: String::new(),
            mq_show_enqueue_form: false,
            mq_enqueue_form: crate::core::MergeTrainEnqueueForm::default(),
            mq_reorder_pos_input: String::new(),
            mq_eject_reason: String::new(),
            mq_eject_confirm_open: false,
            remediation_preview: None,
            live_policy: None,
            compute_scale_provider: crate::core::default_compute_scale_provider(),
            autoscale_decision: None,
            slurm_submit_form: crate::core::SlurmSubmitForm::default(),
            work_sub_view: crate::core::WorkQueueSubView::WorkItems,
            slurm_job_filter: crate::core::SlurmJobFilter::All,
            slurm_selected_job_id: None,
            slurm_lookup_job_input: String::new(),
            slurm_job_detail: None,
            slurm_job_detail_loading: false,
            slurm_job_detail_error: None,
            slurm_log_stream: crate::core::SlurmLogStream::Both,
            slurm_live_tail: true,
            slurm_work_submit_open: false,
            project_show_enroll_form: false,
            projects_show_all: false,
            project_enroll_form: crate::core::ProjectEnrollForm::default(),
            project_slug_edited: false,
            cairn_stage_filter: crate::core::CairnStageFilter::All,
            cairn_archived_loaded: false,
            cairn_archived_loading: false,
            cairn_archived_changes: Vec::new(),
            cairn_repo_filter: None,
            cairn_show_all: false,
            cairn_show_create_form: false,
            cairn_create_form: crate::core::CairnCreateForm::default(),
            cairn_inspected: None,
            cairn_detail: None,
            cairn_detail_loading: false,
            cairn_artifact_tab: crate::core::CairnArtifactTab::Proposal,
            cairn_artifact_editor: iced::widget::text_editor::Content::new(),
            cairn_depend_input: String::new(),
            cairn_validation: None,
            cairn_promote_form: crate::core::CairnPromoteForm::default(),
            cairn_sync_inflight: false,
            slurm_cairn_dag_open: false,
            slurm_cairn_dag_inflight: false,
            slurm_cairn_dag_form: crate::core::SlurmCairnDagForm::default(),
            graph_editor: crate::blueprint::GraphEditorState::new(
                crate::blueprint::EditorDomain::Lattice,
            ),
            editor_import_open: false,
            editor_import_draft: String::new(),
            egglog_editor,
            egglog_output: None,
            egglog_inflight: false,
            hud: crate::shell::actions::tactical::panel::HudState::default(),
        }
    }

    pub(crate) fn title(&self) -> String {
        format!("Kiln — {} ({})", crate::core::tab_label(self.tab), self.url)
    }

    pub(crate) fn theme(&self) -> iced::Theme {
        crate::theme::KilnPalette::for_mode(self.dark_mode).iced_theme()
    }

    pub(crate) fn subscription(&self) -> iced::Subscription<crate::shell::Message> {
        let mut subs = vec![
            iced::time::every(crate::shell::entry::POLL_INTERVAL)
                .map(|_| crate::shell::Message::Tick),
            iced::keyboard::on_key_press(|key, modifiers| {
                Some(crate::shell::Message::KeyPressed(key, modifiers))
            }),
            iced::event::listen_with(crate::shell::actions::tactical::keys::captured_hud_key),
            crate::shell::webnav::browser_route_subscription(),
        ];
        if self.tab == crate::core::CockpitTab::Panes
            && let Some(session) = &self.rio_session
        {
            match session.transport {
                crate::tty::HcTransportKind::LivePty
                | crate::tty::HcTransportKind::CoordinatorStream => {
                    subs.push(
                        iced::time::every(crate::shell::entry::RIO_PTY_POLL_INTERVAL)
                            .map(|_| crate::shell::Message::RioPtyTick),
                    );
                }
                crate::tty::HcTransportKind::HttpSnapshot if self.pane_capture_live => {
                    subs.push(
                        iced::time::every(crate::shell::entry::PANE_CAPTURE_POLL_INTERVAL)
                            .map(|_| crate::shell::Message::CapturePollTick),
                    );
                }
                crate::tty::HcTransportKind::HttpSnapshot => {}
            }
        }
        if self.tab == crate::core::CockpitTab::Work
            && self.work_sub_view == crate::core::WorkQueueSubView::LiveSlurm
            && self.slurm_live_tail
        {
            subs.push(
                iced::time::every(crate::shell::entry::SLURM_LIVE_POLL_INTERVAL)
                    .map(|_| crate::shell::Message::SlurmLiveTick),
            );
        }
        if self.gauges.is_animating() {
            subs.push(iced::window::frames().map(crate::shell::Message::Frame));
        }
        iced::Subscription::batch(subs)
    }
}
