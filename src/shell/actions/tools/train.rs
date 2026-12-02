//! Merge queue selection, enqueue form, reorder, and eject handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_select_mq_pr(&mut self, pr: Option<u64>) -> iced::Task<crate::shell::Message> {
        if self.mq_selected_pr != pr {
            self.mq_selected_pr = pr;
            self.mq_eject_confirm_open = false;
            self.mq_eject_reason.clear();
            self.mq_reorder_pos_input.clear();
        }
        iced::Task::none()
    }

    pub(crate) fn on_toggle_mq_enqueue_form(&mut self) -> iced::Task<crate::shell::Message> {
        self.mq_show_enqueue_form = !self.mq_show_enqueue_form;
        if self.mq_show_enqueue_form {
            if self.mq_enqueue_form.repository.is_empty()
                && let Some(repo) = self
                    .snapshot
                    .merge_train
                    .as_ref()
                    .and_then(|mt| mt.repository.clone())
            {
                self.mq_enqueue_form.repository = repo;
            }
            if let Some(mt) = &self.snapshot.merge_train
                && !mt.target_branch.is_empty()
            {
                self.mq_enqueue_form.target_branch = mt.target_branch.clone();
            }
            if self.mq_enqueue_form.author.is_empty()
                && let Some(actor) = self.active_actor_label()
            {
                self.mq_enqueue_form.author = actor;
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_submit_mq_enqueue(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_merge_train_enqueue_form() {
            Ok(mutation) => self.request_mutation(mutation),
            Err(err) => {
                self.notice = Some(err);
                iced::Task::none()
            }
        }
    }

    pub(crate) fn on_submit_mq_reorder(
        &mut self,
        pr_number: u64,
    ) -> iced::Task<crate::shell::Message> {
        match self.prove_merge_train_reorder_input(pr_number) {
            Ok(mutation) => {
                self.mq_reorder_pos_input.clear();
                self.request_mutation(mutation)
            }
            Err(err) => {
                self.notice = Some(err);
                iced::Task::none()
            }
        }
    }

    pub(crate) fn on_open_mq_eject_confirm(
        &mut self,
        pr_number: u64,
    ) -> iced::Task<crate::shell::Message> {
        self.mq_selected_pr = Some(pr_number);
        self.mq_eject_confirm_open = true;
        iced::Task::none()
    }

    pub(crate) fn on_close_mq_eject_confirm(&mut self) -> iced::Task<crate::shell::Message> {
        self.mq_eject_confirm_open = false;
        self.mq_eject_reason.clear();
        iced::Task::none()
    }

    pub(crate) fn on_submit_mq_eject(
        &mut self,
        pr_number: u64,
    ) -> iced::Task<crate::shell::Message> {
        match self.prove_merge_train_eject(pr_number) {
            Ok(mutation) => self.request_mutation(mutation),
            Err(err) => {
                self.notice = Some(err);
                iced::Task::none()
            }
        }
    }
}
