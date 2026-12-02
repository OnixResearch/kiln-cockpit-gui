//! Slurm live job inspection/submission and work-item filtering/admission handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_submit_slurm_job_form(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_slurm_submit_form() {
            Ok(mutation) => self.request_mutation(mutation),
            Err(err) => {
                self.notice = Some(err);
                iced::Task::none()
            }
        }
    }

    pub(crate) fn on_set_work_sub_view(
        &mut self,
        sub: crate::core::WorkQueueSubView,
    ) -> iced::Task<crate::shell::Message> {
        self.work_sub_view = sub;
        if sub == crate::core::WorkQueueSubView::LiveSlurm {
            if self.slurm_selected_job_id.is_none()
                && let Some(first_id) = self
                    .snapshot
                    .slurm_status
                    .as_ref()
                    .and_then(|s| s.jobs.first())
                    .map(|j| j.external_ref.clone())
            {
                self.slurm_selected_job_id = Some(first_id);
            }
            self.refresh_slurm_live()
        } else {
            iced::Task::none()
        }
    }

    pub(crate) fn select_slurm_job(&mut self, job_id: String) -> iced::Task<crate::shell::Message> {
        let trimmed = job_id.trim().to_owned();
        if trimmed.is_empty() {
            return iced::Task::none();
        }
        self.tab = crate::core::CockpitTab::Work;
        self.work_sub_view = crate::core::WorkQueueSubView::LiveSlurm;
        self.slurm_selected_job_id = Some(trimmed.clone());
        self.slurm_job_detail_loading = true;
        self.slurm_job_detail_error = None;
        let ep_gen = self.endpoint_gen;
        let url = self.url.clone();
        let target_id = trimmed.clone();
        crate::shell::entry::async_task(
            async move { crate::client::fetch_slurm_job_detail(&url, &target_id).await },
            move |res| crate::shell::Message::SlurmJobDetailLoaded(ep_gen, trimmed.clone(), res),
        )
    }

    pub(crate) fn on_inspect_slurm_lookup_job(&mut self) -> iced::Task<crate::shell::Message> {
        match crate::core::validate_slurm_job_id(&self.slurm_lookup_job_input) {
            Ok(valid_id) => self.select_slurm_job(valid_id),
            Err(err) => {
                self.slurm_job_detail_error = Some(err);
                iced::Task::none()
            }
        }
    }

    pub(crate) fn on_toggle_slurm_live_tail(&mut self) -> iced::Task<crate::shell::Message> {
        self.slurm_live_tail = !self.slurm_live_tail;
        if self.slurm_live_tail {
            self.refresh_slurm_live()
        } else {
            iced::Task::none()
        }
    }

    pub(crate) fn refresh_slurm_live(&mut self) -> iced::Task<crate::shell::Message> {
        let ep_gen = self.endpoint_gen;
        let url = self.url.clone();
        let mut tasks = Vec::with_capacity(2);
        tasks.push(crate::shell::entry::async_task(
            async move { crate::client::fetch_slurm_status_live(&url).await },
            move |res| crate::shell::Message::SlurmStatusLoaded(ep_gen, res),
        ));
        if let Some(job_id) = self.slurm_selected_job_id.clone()
            && !self.slurm_job_detail_loading
        {
            self.slurm_job_detail_loading = true;
            let detail_url = self.url.clone();
            let target_id = job_id.clone();
            tasks.push(crate::shell::entry::async_task(
                async move { crate::client::fetch_slurm_job_detail(&detail_url, &target_id).await },
                move |res| crate::shell::Message::SlurmJobDetailLoaded(ep_gen, job_id.clone(), res),
            ));
        }
        iced::Task::batch(tasks)
    }

    pub(crate) fn on_slurm_status_loaded(
        &mut self,
        ep_gen: u64,
        result: Result<Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        if let Ok(status) = result {
            self.snapshot.slurm_status = status;
            if self.slurm_selected_job_id.is_none()
                && self.tab == crate::core::CockpitTab::Work
                && self.work_sub_view == crate::core::WorkQueueSubView::LiveSlurm
                && let Some(first_id) = self
                    .snapshot
                    .slurm_status
                    .as_ref()
                    .and_then(|s| s.jobs.first())
                    .map(|j| j.external_ref.clone())
            {
                return self.select_slurm_job(first_id);
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_slurm_job_detail_loaded(
        &mut self,
        ep_gen: u64,
        job_id: String,
        result: Result<crate::core::SlurmJobDetailView, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen
            || self.slurm_selected_job_id.as_deref() != Some(job_id.as_str())
        {
            return iced::Task::none();
        }
        self.slurm_job_detail_loading = false;
        match result {
            Ok(detail) => {
                self.slurm_job_detail = Some(detail);
                self.slurm_job_detail_error = None;
            }
            Err(err) => {
                self.slurm_job_detail_error = Some(err);
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_copy_slurm_job_log(&mut self) -> iced::Task<crate::shell::Message> {
        if let Some(detail) = &self.slurm_job_detail {
            let body = crate::core::format_slurm_job_log_text(detail, self.slurm_log_stream);
            self.notice = Some(format!(
                "Copied Slurm job {} {} log to clipboard.",
                crate::core::abbreviate_id(&detail.job.external_ref, 14),
                self.slurm_log_stream.label()
            ));
            iced::clipboard::write(body)
        } else {
            self.notice = Some("Select a Slurm job first to copy its logs.".to_owned());
            iced::Task::none()
        }
    }

    pub(crate) fn on_toggle_work_repo_filter(
        &mut self,
        repo: Option<String>,
    ) -> iced::Task<crate::shell::Message> {
        if self.work_repo_filter == repo {
            self.work_repo_filter = None;
        } else {
            self.work_repo_filter = repo;
        }
        iced::Task::none()
    }

    pub(crate) fn on_toggle_work_mine_only(&mut self) -> iced::Task<crate::shell::Message> {
        self.work_mine_only = !self.work_mine_only;
        let is_mine_only = self.work_mine_only;
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        crate::shell::entry::async_task(
            async move { crate::client::fetch_work_scoped(&url, is_mine_only).await },
            move |res| crate::shell::Message::WorkScopedLoaded(ep_gen, res),
        )
    }

    pub(crate) fn on_work_scoped_loaded(
        &mut self,
        ep_gen: u64,
        res: Result<crate::core::FetchOutcome<crate::client::WorkScopeBatch>, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        if let Ok(crate::core::FetchOutcome::Modified(batch)) = res {
            self.snapshot.work = batch.work;
            self.snapshot.work_meta = batch.work_meta;
            self.snapshot.work_summary = batch.work_summary;
        }
        iced::Task::none()
    }

    pub(crate) fn on_submit_work_admit(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_work_admit_form() {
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

    pub(crate) fn on_toggle_inspect_work(
        &mut self,
        key: String,
    ) -> iced::Task<crate::shell::Message> {
        if self.work_inspected_key.as_deref() == Some(key.as_str()) {
            self.work_inspected_key = None;
        } else {
            self.work_inspected_key = Some(key);
        }
        iced::Task::none()
    }
}
