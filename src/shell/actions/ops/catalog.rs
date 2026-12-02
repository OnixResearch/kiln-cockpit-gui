//! Project enrollment, Cairn list filtering, archive loading, and creation handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_project_enroll_repo_changed(
        &mut self,
        val: String,
    ) -> iced::Task<crate::shell::Message> {
        self.project_enroll_form.repository = val.clone();
        if !self.project_slug_edited {
            let derived = val
                .trim()
                .rsplit('/')
                .next()
                .unwrap_or("")
                .trim()
                .to_owned();
            self.project_enroll_form.project = derived;
        }
        iced::Task::none()
    }

    pub(crate) fn on_project_enroll_slug_changed(
        &mut self,
        val: String,
    ) -> iced::Task<crate::shell::Message> {
        self.project_slug_edited = !val.trim().is_empty();
        self.project_enroll_form.project = val;
        iced::Task::none()
    }

    pub(crate) fn on_submit_project_enroll(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_project_enroll_form() {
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

    pub(crate) fn on_set_cairn_stage_filter(
        &mut self,
        stage: crate::core::CairnStageFilter,
    ) -> iced::Task<crate::shell::Message> {
        self.cairn_stage_filter = stage;
        self.cairn_show_all = false;
        if stage == crate::core::CairnStageFilter::Archived
            && !self.cairn_archived_loaded
            && !self.cairn_archived_loading
        {
            return self.trigger_cairn_archived_fetch();
        }
        iced::Task::none()
    }

    pub(crate) fn on_cairn_archived_loaded(
        &mut self,
        ep_gen: u64,
        res: Result<Vec<crate::core::CairnChangeSummaryView>, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.cairn_archived_loading = false;
        match res {
            Ok(archived) => {
                self.cairn_archived_changes = archived;
                self.cairn_archived_loaded = true;
                let current = std::mem::take(&mut self.snapshot.cairn_changes);
                self.snapshot.cairn_changes = crate::core::merge_active_and_archived_cairn_changes(
                    current,
                    &self.cairn_archived_changes,
                );
                let merged_archived =
                    crate::core::summarize_cairn_stages(&self.snapshot.cairn_changes).archived;
                self.notice = Some(format!(
                    "Loaded {merged_archived} archived Cairn change(s)."
                ));
            }
            Err(err) => {
                self.notice = Some(format!("Failed to load archived Cairn changes: {err}"));
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_toggle_cairn_repo_filter(
        &mut self,
        repo: Option<String>,
    ) -> iced::Task<crate::shell::Message> {
        if self.cairn_repo_filter == repo {
            self.cairn_repo_filter = None;
        } else {
            self.cairn_repo_filter = repo;
        }
        self.cairn_show_all = false;
        iced::Task::none()
    }

    pub(crate) fn on_open_work_in_cairn(
        &mut self,
        repository: String,
        change_id: String,
    ) -> iced::Task<crate::shell::Message> {
        if self.modules.is_enabled(crate::core::CockpitTab::Cairn) {
            if self.tab == crate::core::CockpitTab::Panes {
                self.detach_rio_session();
            }
            self.tab = crate::core::CockpitTab::Cairn;
            self.cairn_repo_filter = Some(repository.clone());
            self.cairn_stage_filter = crate::core::CairnStageFilter::All;
            self.cairn_show_all = false;
            self.slurm_cairn_dag_form.repository = repository.clone();
            self.slurm_cairn_dag_form.root_change_id = Some(change_id.clone());
            let is_archived = self
                .snapshot
                .cairn_changes
                .iter()
                .find(|c| c.repository == repository && c.change_id == change_id)
                .is_some_and(|c| c.archived);
            self.cairn_inspected = None;
            return self.inspect_cairn_change(repository, change_id, is_archived);
        }
        self.notice =
            Some("Enable the Cairn module (MODULES drawer) to inspect Cairn changes.".to_owned());
        iced::Task::none()
    }

    pub(crate) fn on_toggle_cairn_create_form(&mut self) -> iced::Task<crate::shell::Message> {
        self.cairn_show_create_form = !self.cairn_show_create_form;
        if self.cairn_show_create_form && self.cairn_create_form.repository.trim().is_empty() {
            if let Some(repo) = &self.cairn_repo_filter {
                self.cairn_create_form.repository = repo.clone();
            } else if let Some(first_proj) = self.snapshot.projects.first() {
                self.cairn_create_form.repository = first_proj.repository.clone();
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_submit_cairn_create(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_cairn_create_form() {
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
}
