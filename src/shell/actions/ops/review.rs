//! Cairn inspector, artifact editor, dependencies, validation, promotion, and sync handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn inspect_cairn_change(
        &mut self,
        repository: String,
        change_id: String,
        is_archived: bool,
    ) -> iced::Task<crate::shell::Message> {
        let is_already_open = self
            .cairn_inspected
            .as_ref()
            .is_some_and(|(r, c, _)| r == &repository && c == &change_id);
        if is_already_open {
            return self.on_close_cairn_inspector();
        }
        self.cairn_inspected = Some((repository.clone(), change_id.clone(), is_archived));
        self.cairn_detail = None;
        self.cairn_detail_loading = true;
        self.cairn_artifact_tab = crate::core::CairnArtifactTab::Proposal;
        self.cairn_artifact_editor = iced::widget::text_editor::Content::new();
        self.cairn_depend_input.clear();
        self.cairn_validation = None;
        self.cairn_promote_form = crate::core::CairnPromoteForm::default();
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        let map_repo = repository.clone();
        let map_id = change_id.clone();
        iced::Task::batch([
            crate::shell::entry::async_task(
                async move {
                    crate::client::fetch_cairn_detail(&url, &repository, &change_id, is_archived)
                        .await
                },
                move |res| {
                    crate::shell::Message::CairnDetailLoaded(
                        ep_gen,
                        map_repo.clone(),
                        map_id.clone(),
                        res,
                    )
                },
            ),
            self.presence_heartbeat_task(),
        ])
    }

    pub(crate) fn on_close_cairn_inspector(&mut self) -> iced::Task<crate::shell::Message> {
        self.cairn_inspected = None;
        self.cairn_detail = None;
        self.cairn_detail_loading = false;
        self.cairn_validation = None;
        iced::Task::none()
    }

    pub(crate) fn on_cairn_detail_loaded(
        &mut self,
        ep_gen: u64,
        repo: String,
        change_id: String,
        res: Result<crate::core::CairnChangeDetailView, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        let is_requested_target = self
            .cairn_inspected
            .as_ref()
            .is_some_and(|(r, c, _)| r == &repo && c == &change_id);
        match res {
            Ok(detail) => {
                let is_open_target = is_requested_target
                    || self
                        .cairn_inspected
                        .as_ref()
                        .is_some_and(|(r, c, _)| r == &detail.repository && c == &detail.change_id);
                if is_open_target {
                    self.cairn_detail_loading = false;
                    let initial_text = match self.cairn_artifact_tab {
                        crate::core::CairnArtifactTab::Proposal => detail.proposal.as_str(),
                        crate::core::CairnArtifactTab::Design => detail.design.as_str(),
                        crate::core::CairnArtifactTab::Tasks => detail.tasks.as_str(),
                    };
                    self.cairn_artifact_editor =
                        iced::widget::text_editor::Content::with_text(initial_text);
                    self.cairn_detail = Some(detail);
                }
            }
            Err(err) => {
                if is_requested_target {
                    self.cairn_detail_loading = false;
                    self.notice = Some(format!("Failed to load Cairn detail: {err}"));
                }
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_select_cairn_artifact_tab(
        &mut self,
        next_tab: crate::core::CairnArtifactTab,
    ) -> iced::Task<crate::shell::Message> {
        if self.cairn_artifact_tab == next_tab {
            return iced::Task::none();
        }
        let current_text = self.cairn_artifact_editor.text();
        if let Some(detail) = &mut self.cairn_detail {
            match self.cairn_artifact_tab {
                crate::core::CairnArtifactTab::Proposal => detail.proposal = current_text,
                crate::core::CairnArtifactTab::Design => detail.design = current_text,
                crate::core::CairnArtifactTab::Tasks => detail.tasks = current_text,
            }
            let next_text = match next_tab {
                crate::core::CairnArtifactTab::Proposal => detail.proposal.as_str(),
                crate::core::CairnArtifactTab::Design => detail.design.as_str(),
                crate::core::CairnArtifactTab::Tasks => detail.tasks.as_str(),
            };
            self.cairn_artifact_editor = iced::widget::text_editor::Content::with_text(next_text);
        }
        self.cairn_artifact_tab = next_tab;
        iced::Task::none()
    }

    pub(crate) fn on_save_cairn_artifact(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_cairn_artifact_save() {
            Ok(mutation) => {
                self.pending = Some(mutation);
                self.notice = None;
            }
            Err(err) => {
                self.notice = Some(err);
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_add_cairn_dependency(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_cairn_add_dependency() {
            Ok(mutation) => {
                self.pending = Some(mutation);
                self.notice = None;
            }
            Err(err) => {
                self.notice = Some(err);
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_validate_cairn_now(
        &mut self,
        repository: String,
        change_id: String,
    ) -> iced::Task<crate::shell::Message> {
        let witness = match self.prove_cairn_validate_target(&repository, &change_id, None) {
            Ok(w) => w,
            Err(err) => {
                self.notice = Some(err);
                return iced::Task::none();
            }
        };
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        let mutation = crate::core::PendingMutation::CairnValidate { witness };
        self.notice = Some("Running Cairn gate validation...".to_owned());
        crate::shell::entry::async_task(
            async move {
                crate::client::execute_mutation_for_connection(
                    &url,
                    &mutation,
                    crate::core::HC_ALL_CONNECTION_ID,
                )
                .await
            },
            move |res| crate::shell::Message::CairnValidatedNow(ep_gen, res),
        )
    }

    pub(crate) fn on_cairn_validated_now(
        &mut self,
        ep_gen: u64,
        res: Result<crate::client::MutationOutcome, crate::client::MutationError>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        match res {
            Ok(outcome) => {
                self.notice = Some(outcome.message);
                if let Some(val) = outcome.cairn_validation {
                    self.cairn_validation = Some(val);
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
            Err(crate::client::MutationError::Conflict(banner)) => {
                self.notice = None;
                self.conflict_banner = Some(banner);
                iced::Task::none()
            }
            Err(crate::client::MutationError::Message(err)) => {
                self.notice = Some(format!("Validation failed: {err}"));
                iced::Task::none()
            }
        }
    }

    pub(crate) fn on_submit_cairn_promote(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_cairn_promote_inspector() {
            Ok(mutation) => {
                self.pending = Some(mutation);
                self.notice = None;
            }
            Err(err) => {
                self.notice = Some(err);
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_sync_all_cairns(&mut self) -> iced::Task<crate::shell::Message> {
        if self.cairn_sync_inflight {
            return iced::Task::none();
        }
        let witness = match self.prove_sync_all_cairns() {
            Ok(w) => w,
            Err(err) => {
                self.notice = Some(err);
                return iced::Task::none();
            }
        };
        self.cairn_sync_inflight = true;
        self.notice = Some("Syncing Cairn changes across enrolled projects...".to_owned());
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move { crate::client::sync_project_cairns(&url, &witness, false).await },
            move |res| crate::shell::Message::CairnsSynced(ep_gen, res),
        )
    }

    pub(crate) fn on_cairns_synced(
        &mut self,
        ep_gen: u64,
        res: Result<
            kiln_fleet_core::wire_types::ProjectsSyncCairnsResponse,
            crate::client::MutationError,
        >,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.cairn_sync_inflight = false;
        match res {
            Ok(resp) => {
                self.notice = Some(crate::core::format_projects_sync_cairns_notice(&resp));
                self.loading = true;
                let url = self.url.clone();
                let conn = self.active_hc_connection.clone();
                let mut tasks = Vec::with_capacity(3);
                tasks.push(self.invalidate_cairn_archived_cache());
                tasks.push(crate::shell::entry::async_task(
                    async move {
                        Box::new(crate::client::fetch_snapshot_for_connection(&url, &conn).await)
                    },
                    move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
                ));
                if self.work_mine_only {
                    let work_url = self.url.clone();
                    tasks.push(crate::shell::entry::async_task(
                        async move { crate::client::fetch_work_scoped(&work_url, true).await },
                        move |work_res| crate::shell::Message::WorkScopedLoaded(ep_gen, work_res),
                    ));
                }
                iced::Task::batch(tasks)
            }
            Err(crate::client::MutationError::Conflict(banner)) => {
                self.notice = None;
                self.conflict_banner = Some(banner);
                iced::Task::none()
            }
            Err(crate::client::MutationError::Message(err)) => {
                self.notice = Some(format!("Sync Cairns failed: {err}"));
                iced::Task::none()
            }
        }
    }
}
