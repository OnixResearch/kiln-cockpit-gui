//! Exhaustive top-level message dispatcher on `CockpitApp`.

impl crate::shell::CockpitApp {
    pub(crate) fn dispatch(
        &mut self,
        message: crate::shell::Message,
    ) -> iced::Task<crate::shell::Message> {
        match message {
            super::Message::Noop => iced::Task::none(),
            super::Message::Frame(now) => self.on_frame(now),
            super::Message::Tick => self.on_tick(),
            super::Message::RefreshNow => self.refresh_now(),
            super::Message::SnapshotLoaded(g, s) => self.on_snapshot_loaded(g, s),
            super::Message::SnapshotChecked(g, o) => self.on_snapshot_checked(g, o),
            super::Message::WatchChecked(g, o) => self.on_watch_checked(g, o),
            super::Message::SseEventArrived(g, r) => self.on_sse_event_arrived(g, r),
            super::Message::CockpitSseChunkArrived(g, r) => self.on_cockpit_sse_chunk_arrived(g, r),
            super::Message::FleetPulseLoaded(g, p) => self.on_fleet_pulse_loaded(g, p),
            super::Message::TriggerMantleCanary => self.on_trigger_mantle_canary(),
            super::Message::TriggerMantleProjectBuild(p) => self.on_trigger_mantle_project_build(p),
            super::Message::MantleTriggerFinished(g, r) => self.on_mantle_trigger_finished(g, r),
            super::Message::KeyPressed(k, m) => self.on_key_pressed(k, m),
            super::Message::SelectTab(tab) => self.select_tab(tab),
            super::Message::ToggleModulesDrawer => {
                self.set_none(|s| s.modules_drawer_open = !s.modules_drawer_open)
            }
            super::Message::ToggleModule(tab) => self.on_toggle_module(tab),
            super::Message::ResetModulesDefault => self.on_reset_modules_default(),
            super::Message::SwitchEndpoint(url) => self.on_switch_endpoint(url),
            super::Message::ToggleTheme => self.set_none(|s| s.dark_mode = !s.dark_mode),
            super::Message::DismissNotice => self.set_none(|s| s.notice = None),
            super::Message::DismissConflict => self.set_none(|s| s.conflict_banner = None),
            super::Message::ReloadAfterConflict => self.on_reload_after_conflict(),
            super::Message::FilterChanged(v) => self.set_none(|s| s.filter = v),
            super::Message::NudgeChanged(v) => self.set_none(|s| s.nudge_text = v),
            super::Message::FinalizerReasonChanged(v) => self.set_none(|s| s.finalizer_reason = v),
            super::Message::RequestMutation(m) => self.request_mutation(m),
            super::Message::CancelMutation => self.on_cancel_mutation(),
            super::Message::ConfirmMutation => self.on_confirm_mutation(),
            super::Message::MutationFinished(g, r) => self.on_mutation_finished(g, r),
            super::Message::PreviewRemediation => self.on_preview_remediation(),
            super::Message::RemediationPreviewed(g, r) => self.on_remediation_previewed(g, r),
            super::Message::SelectComputeScaleProvider(p) => {
                self.set_none(|s| s.compute_scale_provider = p)
            }
            super::Message::PlanComputeScale => self.on_plan_compute_scale(),
            super::Message::ComputeScalePlanned(g, r) => self.on_compute_scale_planned(g, r),
            super::Message::ClaimRenewSessionInputChanged(v) => {
                self.set_none(|s| s.claim_renew_session_input = v)
            }
            super::Message::RequestRenewSession(v) => self.on_request_renew_session(v),
            super::Message::SlurmPartitionChanged(v) => self.f_slurm_partition(v),
            super::Message::SlurmCpusChanged(v) => self.set_none(|s| s.slurm_submit_form.cpus = v),
            super::Message::SlurmMemChanged(v) => self.set_none(|s| s.slurm_submit_form.mem_mb = v),
            super::Message::SlurmGpusChanged(v) => self.set_none(|s| s.slurm_submit_form.gpus = v),
            super::Message::SlurmTimeChanged(v) => self.f_slurm_time(v),
            super::Message::SlurmCommandChanged(v) => self.f_slurm_cmd(v),
            super::Message::SubmitSlurmJobForm => self.on_submit_slurm_job_form(),
            super::Message::SetWorkSubView(sub) => self.on_set_work_sub_view(sub),
            super::Message::SetSlurmJobFilter(f) => self.set_none(|s| s.slurm_job_filter = f),
            super::Message::SelectSlurmJob(id) => self.select_slurm_job(id),
            super::Message::SlurmLookupJobInputChanged(v) => self.f_slurm_lookup(v),
            super::Message::InspectSlurmLookupJob => self.on_inspect_slurm_lookup_job(),
            super::Message::SetSlurmLogStream(st) => self.set_none(|s| s.slurm_log_stream = st),
            super::Message::ToggleSlurmLiveTail => self.on_toggle_slurm_live_tail(),
            super::Message::ToggleSlurmWorkSubmitForm => self.f_slurm_submit_toggle(),
            super::Message::RefreshSlurmLive | super::Message::SlurmLiveTick => {
                self.refresh_slurm_live()
            }
            super::Message::SlurmStatusLoaded(g, r) => self.on_slurm_status_loaded(g, r),
            super::Message::SlurmJobDetailLoaded(g, i, r) => {
                self.on_slurm_job_detail_loaded(g, i, r)
            }
            super::Message::CopySlurmJobLog => self.on_copy_slurm_job_log(),
            super::Message::SelectHcConnection(id) => self.on_select_hc_connection(id),
            super::Message::HcWindowsLoaded(g, c, r) => self.on_hc_windows_loaded(g, c, r),
            super::Message::ToggleHcRegisterForm => self.f_hc_toggle(),
            super::Message::HcRegisterLabelChanged(v) => self.f_hc_label(v),
            super::Message::HcRegisterSocketChanged(v) => self.f_hc_socket(v),
            super::Message::HcRegisterHerdrMachineChanged(v) => self.f_hc_herdr(v),
            super::Message::HcRegisterMachineChanged(v) => self.f_hc_machine(v),
            super::Message::SubmitHcRegister => self.on_submit_hc_register(),
            super::Message::RequestRemoveHcConnection(id, l) => self.on_request_remove_hc(id, l),
            super::Message::OpenRioPane(m, p) => self.open_rio_pane(m, p),
            super::Message::PaneControlLoaded(g, r) => self.on_pane_control_loaded(g, r),
            super::Message::AcquirePaneControl(f) => self.on_acquire_pane_control(f),
            super::Message::ReleasePaneControl(f) => self.on_release_pane_control(f),
            super::Message::PaneControlMutated(g, r) => self.on_pane_control_mutated(g, r),
            super::Message::PaneControlAutoRenewed(g, m, p, r) => {
                self.on_pane_control_auto_renewed(g, m, p, r)
            }
            super::Message::PresenceHeartbeatSent(g, r) => self.on_presence_heartbeat_sent(g, r),
            super::Message::RioPtyTick => self.on_rio_pty_tick(),
            super::Message::RioAction(act) => self.on_rio_action(act),
            super::Message::RioCopy => self.f_rio_copy(),
            super::Message::ToggleRioMode => self.on_toggle_rio_mode(),
            super::Message::RioQuickSendChanged(v) => self.set_none(|s| s.rio_quick_send = v),
            super::Message::RioQuickSendSubmit => self.on_rio_quick_send_submit(),
            super::Message::RioSendCtrlC => self.on_rio_send_ctrl_c(),
            super::Message::RioSendEsc => self.on_rio_send_esc(),
            super::Message::RioInterruptPane => self.on_rio_interrupt_pane(),
            super::Message::RioClipboardLoaded(t) => self.on_rio_clipboard_loaded(t),
            super::Message::RioWindowOpFinished(g, r) => self.on_rio_window_op_finished(g, r),
            super::Message::DetachRio => self.on_detach_rio(),
            super::Message::CapturePollTick => self.on_capture_poll_tick(),
            super::Message::TogglePaneCaptureLive => {
                self.set_none(|s| s.pane_capture_live = !s.pane_capture_live)
            }
            super::Message::PaneCaptured(g, is_poll, r) => self.on_pane_captured(g, is_poll, r),
            super::Message::SetWorkStatusFilter(f) => self.set_none(|s| s.work_status_filter = f),
            super::Message::ToggleWorkRepoFilter(r) => self.on_toggle_work_repo_filter(r),
            super::Message::ToggleWorkMineOnly => self.on_toggle_work_mine_only(),
            super::Message::WorkScopedLoaded(g, r) => self.on_work_scoped_loaded(g, r),
            super::Message::CycleWorkSortMode => {
                self.set_none(|s| s.work_sort_mode = s.work_sort_mode.next())
            }
            super::Message::ToggleWorkAdmitForm => self.f_admit_toggle(),
            super::Message::WorkAdmitRepoChanged(v) => self.f_admit_repo(v),
            super::Message::WorkAdmitTitleChanged(v) => self.f_admit_title(v),
            super::Message::WorkAdmitOutcomeChanged(v) => self.f_admit_outcome(v),
            super::Message::WorkAdmitPathsChanged(v) => self.f_admit_paths(v),
            super::Message::WorkAdmitPriorityChanged(v) => self.f_admit_prio(v),
            super::Message::WorkAdmitBudgetChanged(v) => self.f_admit_budget(v),
            super::Message::ToggleWorkAdmitInteractive => self.f_admit_inter(),
            super::Message::SubmitWorkAdmit => self.on_submit_work_admit(),
            super::Message::ToggleInspectWork(k) => self.on_toggle_inspect_work(k),
            super::Message::ToggleWorkShowAll => {
                self.set_none(|s| s.work_show_all = !s.work_show_all)
            }
            super::Message::ToggleProjectEnrollForm => self.f_enroll_toggle(),
            super::Message::ToggleProjectsShowAll => {
                self.set_none(|s| s.projects_show_all = !s.projects_show_all)
            }
            super::Message::ProjectEnrollRepoChanged(v) => self.on_project_enroll_repo_changed(v),
            super::Message::ProjectEnrollSlugChanged(v) => self.on_project_enroll_slug_changed(v),
            super::Message::ProjectEnrollCheckoutChanged(v) => self.f_enroll_checkout(v),
            super::Message::ToggleProjectEnrollMode => self.f_enroll_mode(),
            super::Message::SubmitProjectEnroll => self.on_submit_project_enroll(),
            super::Message::SetCairnStageFilter(st) => self.on_set_cairn_stage_filter(st),
            super::Message::CairnArchivedLoaded(g, r) => self.on_cairn_archived_loaded(g, r),
            super::Message::ToggleCairnRepoFilter(r) => self.on_toggle_cairn_repo_filter(r),
            super::Message::ToggleCairnShowAll => {
                self.set_none(|s| s.cairn_show_all = !s.cairn_show_all)
            }
            super::Message::OpenWorkInCairn(r, id) => self.on_open_work_in_cairn(r, id),
            super::Message::ToggleCairnCreateForm => self.on_toggle_cairn_create_form(),
            super::Message::CairnCreateRepoChanged(v) => self.f_cairn_repo(v),
            super::Message::CairnCreateIdChanged(v) => self.f_cairn_id(v),
            super::Message::CairnCreateRequestChanged(v) => self.f_cairn_req(v),
            super::Message::CairnCreateDomainChanged(v) => self.f_cairn_dom(v),
            super::Message::SubmitCairnCreate => self.on_submit_cairn_create(),
            super::Message::InspectCairnChange(r, i, a) => self.inspect_cairn_change(r, i, a),
            super::Message::CloseCairnInspector => self.on_close_cairn_inspector(),
            super::Message::CairnDetailLoaded(g, r, i, s) => {
                self.on_cairn_detail_loaded(g, r, i, s)
            }
            super::Message::SelectCairnArtifactTab(t) => self.on_select_cairn_artifact_tab(t),
            super::Message::CairnArtifactEdited(a) => {
                self.set_none(|s| s.cairn_artifact_editor.perform(a))
            }
            super::Message::SaveCairnArtifact => self.on_save_cairn_artifact(),
            super::Message::CairnDependInputChanged(v) => {
                self.set_none(|s| s.cairn_depend_input = v)
            }
            super::Message::AddCairnDependency => self.on_add_cairn_dependency(),
            super::Message::ValidateCairnNow(r, id) => self.on_validate_cairn_now(r, id),
            super::Message::CairnValidatedNow(g, r) => self.on_cairn_validated_now(g, r),
            super::Message::CairnPromotePriorityChanged(v) => self.f_prom_prio(v),
            super::Message::CairnPromoteBudgetChanged(v) => self.f_prom_budget(v),
            super::Message::CairnPromotePathsChanged(v) => self.f_prom_paths(v),
            super::Message::ToggleCairnPromoteInteractive => self.f_prom_inter(),
            super::Message::SubmitCairnPromote => self.on_submit_cairn_promote(),
            super::Message::SyncAllCairns => self.on_sync_all_cairns(),
            super::Message::CairnsSynced(g, r) => self.on_cairns_synced(g, r),
            super::Message::ToggleSlurmCairnDagPanel => self.on_toggle_slurm_cairn_dag_panel(),
            super::Message::PrepareSlurmCairnDag {
                repository,
                change_id,
            } => self.on_prepare_slurm_cairn_dag(repository, change_id),
            super::Message::SlurmCairnDagRepoSelected(r) => {
                self.on_slurm_cairn_dag_repo_selected(r)
            }
            super::Message::SlurmCairnDagRootSelected(r) => self.f_dag_root(r),
            super::Message::SlurmCairnDagRootInputChanged(v) => {
                self.on_slurm_cairn_dag_root_input_changed(v)
            }
            super::Message::SlurmCairnDagAgentSelected(a) => self.f_dag_agent(a),
            super::Message::SlurmCairnDagPartitionSelected(p) => self.f_dag_part(p),
            super::Message::SlurmCairnDagCpusChanged(c) => self.f_dag_cpus(c),
            super::Message::RunSlurmCairnDagForChange {
                repository,
                change_id,
                dry_run,
            } => self.on_run_slurm_cairn_dag_for_change(repository, change_id, dry_run),
            super::Message::RunSlurmCairnDag { dry_run } => self.run_slurm_cairn_dag(dry_run),
            super::Message::SlurmCairnDagLaunched(g, r) => self.on_slurm_cairn_dag_launched(g, r),
            super::Message::EditorSwitchDomain(d) => {
                self.set_none(|s| s.graph_editor.switch_domain(d))
            }
            super::Message::EditorAddNode(k) => self.on_editor_add_node(k),
            super::Message::EditorSelectNode(id) => {
                self.set_none(|s| s.graph_editor.select_node(id, false))
            }
            super::Message::EditorFocusDiagnosticNode(id) => self.on_editor_focus_diagnostic(id),
            super::Message::EditorClearSelection => {
                self.set_none(|s| s.graph_editor.clear_selection())
            }
            super::Message::EditorBeginDragNode(id, x, y) => self.on_editor_begin_drag(id, x, y),
            super::Message::EditorDragNode(id, x, y) => self.on_editor_drag(id, x, y),
            super::Message::EditorStartWiring(p) => self.on_editor_start_wiring(p),
            super::Message::EditorCommitWiring(p) => self.on_editor_commit_wiring(p),
            super::Message::EditorCancelWiring => self.set_none(|s| s.graph_editor.cancel_wiring()),
            super::Message::EditorDisconnectEdge(e) => self.on_editor_disconnect_edge(e),
            super::Message::EditorDeleteSelected => self.f_ed_delete(),
            super::Message::EditorSnapSelectedNode => self.on_editor_snap_selected(),
            super::Message::EditorAutoLayout => self.set_none(|s| s.graph_editor.run_auto_layout()),
            super::Message::EditorToggleLayoutDirection => {
                self.set_none(|s| s.graph_editor.toggle_layout_direction())
            }
            super::Message::EditorUndo => self.f_ed_undo(),
            super::Message::EditorRedo => self.f_ed_redo(),
            super::Message::EditorPan(dx, dy) => self.set_none(|s| s.graph_editor.pan_by(dx, dy)),
            super::Message::EditorZoomSet(z) => self.set_none(|s| s.graph_editor.set_zoom(z)),
            super::Message::EditorZoomDelta(d) => {
                self.set_none(|s| s.graph_editor.set_zoom(s.graph_editor.zoom + d))
            }
            super::Message::EditorFitView(w, h) => {
                self.set_none(|s| s.graph_editor.fit_to_viewport(w, h))
            }
            super::Message::EditorSelectedTitleChanged(v) => self.on_editor_title_changed(v),
            super::Message::EditorSelectedDetailChanged(v) => self.on_editor_detail_changed(v),
            super::Message::EditorSelectedSlugChanged(v) => self.on_editor_slug_changed(v),
            super::Message::EditorSelectedProfileChanged(v) => self.on_editor_profile_changed(v),
            super::Message::EditorSelectedTimeoutChanged(v) => self.on_editor_timeout_changed(v),
            super::Message::EditorLoadCairnProject(r) => self.on_editor_load_cairn_project(r),
            super::Message::EditorSetExportFormat(f) => self.f_ed_fmt(f),
            super::Message::EditorCopyExport => self.on_editor_copy_export(),
            super::Message::EditorSaveExport => self.on_editor_save_export(),
            super::Message::EditorToggleImportBox => {
                self.set_none(|s| s.editor_import_open = !s.editor_import_open)
            }
            super::Message::EditorImportDraftChanged(v) => {
                self.set_none(|s| s.editor_import_draft = v)
            }
            super::Message::EditorApplyImportJson => self.on_editor_apply_import_json(),
            super::Message::EgglogEdited(a) => self.on_egglog_edited(a),
            super::Message::LoadEgglogSample(s) => self.on_load_egglog_sample(s),
            super::Message::RunEgglogRemote => self.on_run_egglog_remote(),
            super::Message::RunEgglogOffline => self.on_run_egglog_offline(),
            super::Message::EgglogFinished(g, r) => self.on_egglog_finished(g, r),
            super::Message::ClearEgglogOutput => self.set_none(|s| s.egglog_output = None),
            super::Message::Ui(msg) => self.on_ui(msg),
            super::Message::SetMergeQueueFilter(f) => self.set_none(|s| s.mq_filter = f),
            super::Message::SelectMergeQueuePr(pr) => self.on_select_mq_pr(pr),
            super::Message::MergeQueuePauseReasonChanged(v) => {
                self.set_none(|s| s.mq_pause_reason = v)
            }
            super::Message::ToggleMergeQueueEnqueueForm => self.on_toggle_mq_enqueue_form(),
            super::Message::MergeQueueEnqueuePrChanged(v) => self.f_mq_pr(v),
            super::Message::MergeQueueEnqueueRepoChanged(v) => self.f_mq_repo(v),
            super::Message::MergeQueueEnqueueBranchChanged(v) => self.f_mq_branch(v),
            super::Message::MergeQueueEnqueueShaChanged(v) => self.f_mq_sha(v),
            super::Message::MergeQueueEnqueueChangeIdChanged(v) => self.f_mq_cid(v),
            super::Message::MergeQueueEnqueueAuthorChanged(v) => self.f_mq_author(v),
            super::Message::MergeQueueEnqueuePathsChanged(v) => self.f_mq_paths(v),
            super::Message::ToggleMergeQueueEnqueueReviewed => self.f_mq_reviewed(),
            super::Message::SubmitMergeQueueEnqueue => self.on_submit_mq_enqueue(),
            super::Message::MergeQueueReorderPosChanged(v) => {
                self.set_none(|s| s.mq_reorder_pos_input = v)
            }
            super::Message::SubmitMergeQueueReorder(pr) => self.on_submit_mq_reorder(pr),
            super::Message::MergeQueueEjectReasonChanged(v) => {
                self.set_none(|s| s.mq_eject_reason = v)
            }
            super::Message::OpenMergeQueueEjectConfirm(pr) => self.on_open_mq_eject_confirm(pr),
            super::Message::CloseMergeQueueEjectConfirm => self.on_close_mq_eject_confirm(),
            super::Message::SubmitMergeQueueEject(pr) => self.on_submit_mq_eject(pr),
        }
    }
}
