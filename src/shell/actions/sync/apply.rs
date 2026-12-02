//! Pending mutation staging, confirmation, cancellation, and completion handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn request_mutation(
        &mut self,
        mutation: crate::core::PendingMutation,
    ) -> iced::Task<crate::shell::Message> {
        if let crate::core::PendingMutation::MergeTrainDequeue { reason, .. } = &mutation
            && let Err(err) = crate::core::normalize_merge_train_dequeue_reason(reason)
        {
            self.notice = Some(err);
            return iced::Task::none();
        }
        self.pending = Some(mutation);
        iced::Task::none()
    }

    pub(crate) fn on_cancel_mutation(&mut self) -> iced::Task<crate::shell::Message> {
        self.pending = None;
        self.notice = None;
        iced::Task::none()
    }

    pub(crate) fn on_confirm_mutation(&mut self) -> iced::Task<crate::shell::Message> {
        let Some(mutation) = self.pending.take() else {
            return iced::Task::none();
        };
        if let Err(reason) =
            crate::core::check_freshness(self.snapshot.observed_at_ms, crate::client::unix_now_ms())
        {
            self.notice = Some(reason);
            return iced::Task::none();
        }
        let url = self.url.clone();
        let conn = self.active_hc_connection.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move {
                crate::client::execute_mutation_for_connection(&url, &mutation, &conn).await
            },
            move |res| crate::shell::Message::MutationFinished(ep_gen, res),
        )
    }

    pub(crate) fn on_mutation_finished(
        &mut self,
        ep_gen: u64,
        res: Result<crate::client::MutationOutcome, crate::client::MutationError>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        match res {
            Ok(outcome) => self.on_mutation_outcome_ok(ep_gen, outcome),
            Err(crate::client::MutationError::Conflict(banner)) => {
                self.notice = None;
                self.conflict_banner = Some(banner);
                iced::Task::none()
            }
            Err(crate::client::MutationError::Message(err)) => {
                self.notice = Some(format!("Action failed: {err}"));
                iced::Task::none()
            }
        }
    }

    fn on_mutation_outcome_ok(
        &mut self,
        ep_gen: u64,
        outcome: crate::client::MutationOutcome,
    ) -> iced::Task<crate::shell::Message> {
        let has_invalidated_archived = self.record_mutation_outcome(outcome);
        self.loading = true;
        let url = self.url.clone();
        let conn = self.active_hc_connection.clone();
        let mut tasks = Vec::with_capacity(3);
        tasks.push(crate::shell::entry::async_task(
            async move {
                Box::new(crate::client::fetch_snapshot_for_connection(&url, &conn).await)
            },
            move |snap| crate::shell::Message::SnapshotLoaded(ep_gen, snap),
        ));
        if has_invalidated_archived {
            tasks.push(self.invalidate_cairn_archived_cache());
        }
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
        iced::Task::batch(tasks)
    }

    fn record_mutation_outcome(&mut self, outcome: crate::client::MutationOutcome) -> bool {
        self.notice = Some(outcome.message.clone());
        if let Some(policy) = outcome.live_policy {
            self.live_policy = Some(policy);
        }
        if let Some(decision) = outcome.autoscale_decision {
            self.autoscale_decision = Some(decision);
        }
        if let Some(validation) = outcome.cairn_validation {
            self.cairn_validation = Some(validation);
        }
        if let Some(wave) = outcome.slurm_cairn_dag_wave {
            self.slurm_cairn_dag_form.last_wave = Some(wave);
            self.slurm_cairn_dag_open = true;
        }
        if let Some(profile) = outcome.registered_hc_connection {
            self.hc_show_register_form = false;
            self.hc_register_form = crate::core::HcConnectionRegisterForm::default();
            self.active_hc_connection = profile.id;
            self.detach_rio_session();
        }
        if let Some(removed_id) = outcome.removed_hc_connection_id
            && self.active_hc_connection.eq_ignore_ascii_case(&removed_id)
        {
            self.active_hc_connection = crate::core::HC_ALL_CONNECTION_ID.to_owned();
            self.detach_rio_session();
        }
        let mut has_invalidated_archived = false;
        if outcome.message.starts_with("Archived Cairn change") {
            has_invalidated_archived = true;
            if let Some((_, _, is_archived)) = &mut self.cairn_inspected {
                *is_archived = true;
            }
        }
        if outcome.message.starts_with("Enqueued PR #") {
            self.mq_show_enqueue_form = false;
            self.mq_enqueue_form = crate::core::MergeTrainEnqueueForm::default();
        }
        if outcome.message.starts_with("Dequeued PR #") {
            self.mq_eject_confirm_open = false;
            self.mq_eject_reason.clear();
        }
        if outcome.message == "Merge train paused." {
            self.mq_pause_reason.clear();
        }
        has_invalidated_archived
    }
}
