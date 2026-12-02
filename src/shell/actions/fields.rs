//! Single-field mutation and form-input update helpers on `CockpitApp`.

impl crate::shell::CockpitApp {
    pub(crate) fn set_none(
        &mut self,
        apply: impl FnOnce(&mut Self),
    ) -> iced::Task<crate::shell::Message> {
        apply(self);
        iced::Task::none()
    }

    pub(crate) fn f_slurm_partition(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_submit_form.partition = v)
    }

    pub(crate) fn f_slurm_time(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_submit_form.time_min = v)
    }

    pub(crate) fn f_slurm_cmd(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_submit_form.command = v)
    }

    pub(crate) fn f_slurm_lookup(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_lookup_job_input = v)
    }

    pub(crate) fn f_slurm_submit_toggle(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_work_submit_open = !s.slurm_work_submit_open)
    }

    pub(crate) fn f_hc_toggle(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.hc_show_register_form = !s.hc_show_register_form)
    }

    pub(crate) fn f_hc_label(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.hc_register_form.label = v)
    }

    pub(crate) fn f_hc_socket(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.hc_register_form.socket_path = v)
    }

    pub(crate) fn f_hc_herdr(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.hc_register_form.herdr_machine = v)
    }

    pub(crate) fn f_hc_machine(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.hc_register_form.machine = v)
    }

    pub(crate) fn f_admit_toggle(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_show_admit_form = !s.work_show_admit_form)
    }

    pub(crate) fn f_admit_repo(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_admit_form.repository = v)
    }

    pub(crate) fn f_admit_title(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_admit_form.title = v)
    }

    pub(crate) fn f_admit_outcome(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_admit_form.requested_outcome = v)
    }

    pub(crate) fn f_admit_paths(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_admit_form.permitted_paths = v)
    }

    pub(crate) fn f_admit_prio(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_admit_form.priority = v)
    }

    pub(crate) fn f_admit_budget(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_admit_form.budget_attempts = v)
    }

    pub(crate) fn f_admit_inter(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.work_admit_form.interactive = !s.work_admit_form.interactive)
    }

    pub(crate) fn f_enroll_toggle(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.project_show_enroll_form = !s.project_show_enroll_form)
    }

    pub(crate) fn f_enroll_checkout(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.project_enroll_form.checkout = v)
    }

    pub(crate) fn f_enroll_mode(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.project_enroll_form.dispatchable = !s.project_enroll_form.dispatchable)
    }

    pub(crate) fn f_cairn_repo(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_create_form.repository = v)
    }

    pub(crate) fn f_cairn_id(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_create_form.change_id = v)
    }

    pub(crate) fn f_cairn_req(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_create_form.request = v)
    }

    pub(crate) fn f_cairn_dom(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_create_form.domain = v)
    }

    pub(crate) fn f_prom_prio(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_promote_form.priority = v)
    }

    pub(crate) fn f_prom_budget(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_promote_form.budget_attempts = v)
    }

    pub(crate) fn f_prom_paths(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_promote_form.permitted_paths = v)
    }

    pub(crate) fn f_prom_inter(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.cairn_promote_form.interactive = !s.cairn_promote_form.interactive)
    }

    pub(crate) fn f_dag_root(&mut self, r: Option<String>) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_cairn_dag_form.root_change_id = r)
    }

    pub(crate) fn f_dag_agent(&mut self, a: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_cairn_dag_form.agent_kind = a)
    }

    pub(crate) fn f_dag_part(&mut self, p: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_cairn_dag_form.partition = p)
    }

    pub(crate) fn f_dag_cpus(&mut self, c: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.slurm_cairn_dag_form.cpus = c)
    }

    pub(crate) fn f_mq_pr(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.pr_number = v)
    }

    pub(crate) fn f_mq_repo(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.repository = v)
    }

    pub(crate) fn f_mq_branch(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.target_branch = v)
    }

    pub(crate) fn f_mq_sha(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.head_sha = v)
    }

    pub(crate) fn f_mq_cid(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.change_id = v)
    }

    pub(crate) fn f_mq_author(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.author = v)
    }

    pub(crate) fn f_mq_paths(&mut self, v: String) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.touched_paths = v)
    }

    pub(crate) fn f_mq_reviewed(&mut self) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| s.mq_enqueue_form.reviewed = !s.mq_enqueue_form.reviewed)
    }

    pub(crate) fn f_ed_fmt(
        &mut self,
        f: crate::blueprint::ExportFormat,
    ) -> iced::Task<crate::shell::Message> {
        self.set_none(|s| {
            s.graph_editor.export_format = f.normalize_for_domain(s.graph_editor.domain);
        })
    }

    pub(crate) fn f_rio_copy(&mut self) -> iced::Task<crate::shell::Message> {
        let sel = self.rio_selection_text.clone();
        self.on_rio_copy_requested(sel)
    }

    pub(crate) fn f_ed_delete(&mut self) -> iced::Task<crate::shell::Message> {
        self.graph_editor.delete_selected();
        iced::Task::none()
    }

    pub(crate) fn f_ed_undo(&mut self) -> iced::Task<crate::shell::Message> {
        self.graph_editor.undo();
        iced::Task::none()
    }

    pub(crate) fn f_ed_redo(&mut self) -> iced::Task<crate::shell::Message> {
        self.graph_editor.redo();
        iced::Task::none()
    }
}
