//! Slurm Cairn DAG planner and wave-launch handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_toggle_slurm_cairn_dag_panel(&mut self) -> iced::Task<crate::shell::Message> {
        self.slurm_cairn_dag_open = !self.slurm_cairn_dag_open;
        if self.slurm_cairn_dag_open {
            if self.slurm_cairn_dag_form.repository.trim().is_empty() {
                if let Some(repo) = &self.cairn_repo_filter {
                    self.slurm_cairn_dag_form.repository = repo.clone();
                } else if let Some((repo, _, _)) = &self.cairn_inspected {
                    self.slurm_cairn_dag_form.repository = repo.clone();
                } else if let Some(first_repo) = crate::core::slurm_cairn_dag_candidate_repos(
                    &self.snapshot.projects,
                    &self.snapshot.cairn_changes,
                )
                .into_iter()
                .next()
                {
                    self.slurm_cairn_dag_form.repository = first_repo;
                }
            }
            if self.slurm_cairn_dag_form.root_change_id.is_none()
                && let Some((inspected_repo, inspected_id, is_archived)) = &self.cairn_inspected
                && !is_archived
                && inspected_repo == &self.slurm_cairn_dag_form.repository
            {
                self.slurm_cairn_dag_form.root_change_id = Some(inspected_id.clone());
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_prepare_slurm_cairn_dag(
        &mut self,
        repository: String,
        change_id: String,
    ) -> iced::Task<crate::shell::Message> {
        self.slurm_cairn_dag_open = true;
        self.slurm_cairn_dag_form.repository = repository;
        self.slurm_cairn_dag_form.root_change_id = Some(change_id);
        iced::Task::none()
    }

    pub(crate) fn on_slurm_cairn_dag_repo_selected(
        &mut self,
        repo: String,
    ) -> iced::Task<crate::shell::Message> {
        if self.slurm_cairn_dag_form.repository != repo {
            self.slurm_cairn_dag_form.repository = repo;
            self.slurm_cairn_dag_form.root_change_id = self
                .cairn_inspected
                .as_ref()
                .filter(|(r, _, is_archived)| {
                    !is_archived && r == &self.slurm_cairn_dag_form.repository
                })
                .map(|(_, cid, _)| cid.clone());
        }
        iced::Task::none()
    }

    pub(crate) fn on_slurm_cairn_dag_root_input_changed(
        &mut self,
        raw: String,
    ) -> iced::Task<crate::shell::Message> {
        let trimmed = raw.trim();
        self.slurm_cairn_dag_form.root_change_id =
            (!trimmed.is_empty()).then(|| trimmed.to_owned());
        iced::Task::none()
    }

    pub(crate) fn on_run_slurm_cairn_dag_for_change(
        &mut self,
        repository: String,
        change_id: String,
        is_dry_run: bool,
    ) -> iced::Task<crate::shell::Message> {
        self.slurm_cairn_dag_form.repository = repository;
        self.slurm_cairn_dag_form.root_change_id = Some(change_id);
        self.run_slurm_cairn_dag(is_dry_run)
    }

    pub(crate) fn run_slurm_cairn_dag(
        &mut self,
        is_dry_run: bool,
    ) -> iced::Task<crate::shell::Message> {
        self.slurm_cairn_dag_form.dry_run = is_dry_run;
        let repo = self.slurm_cairn_dag_form.repository.clone();
        let root = self.slurm_cairn_dag_form.root_change_id.clone();
        if is_dry_run {
            if self.slurm_cairn_dag_inflight {
                return iced::Task::none();
            }
            match self.prove_slurm_cairn_dag_plan_for(&repo, root.as_deref()) {
                Ok(witness) => {
                    self.slurm_cairn_dag_inflight = true;
                    self.notice = Some("Previewing Slurm Cairn DAG wave (dry-run)...".to_owned());
                    let url = self.url.clone();
                    let ep_gen = self.endpoint_gen;
                    crate::shell::entry::async_task(
                        async move { crate::client::plan_slurm_cairn_dag(&url, &witness).await },
                        move |res| crate::shell::Message::SlurmCairnDagLaunched(ep_gen, res),
                    )
                }
                Err(err) => {
                    self.notice = Some(err);
                    iced::Task::none()
                }
            }
        } else {
            match self.prove_slurm_cairn_dag_launch_for(&repo, root.as_deref()) {
                Ok(witness) => {
                    self.request_mutation(crate::core::PendingMutation::LaunchSlurmCairnDag {
                        witness,
                    })
                }
                Err(err) => {
                    self.notice = Some(err);
                    iced::Task::none()
                }
            }
        }
    }

    pub(crate) fn on_slurm_cairn_dag_launched(
        &mut self,
        ep_gen: u64,
        res: Result<
            kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse,
            crate::client::MutationError,
        >,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.slurm_cairn_dag_inflight = false;
        match res {
            Ok(resp) => {
                self.notice = Some(crate::core::format_slurm_cairn_dag_launch_notice(&resp));
                self.slurm_cairn_dag_form.last_wave = Some(resp);
            }
            Err(crate::client::MutationError::Conflict(banner)) => {
                self.notice = None;
                self.conflict_banner = Some(banner);
            }
            Err(crate::client::MutationError::Message(err)) => {
                self.notice = Some(format!("Slurm DAG preview failed: {err}"));
            }
        }
        iced::Task::none()
    }
}
