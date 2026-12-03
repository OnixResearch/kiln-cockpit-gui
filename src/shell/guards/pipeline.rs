//! Slurm Cairn DAG, merge train, and Egglog remote proof helpers on `CockpitApp`.

impl crate::shell::CockpitApp {
    pub(crate) fn prove_slurm_cairn_dag_plan_for(
        &self,
        repository: &str,
        root_change_id: Option<&str>,
    ) -> Result<crate::core::VerifiedSlurmCairnDagPlan, String> {
        let mut form = self.slurm_cairn_dag_form.clone();
        form.repository = repository.to_owned();
        form.root_change_id = root_change_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        form.dry_run = true;
        let req = crate::core::build_slurm_cairn_dag_launch_request(&form)?;
        let auth = self.caller_auth_context();
        let candidates = crate::core::cairn_launch_candidates(&self.snapshot.cairn_changes);
        let readiness =
            crate::core::slurm_readiness_from_status(self.snapshot.slurm_status.as_ref());
        let has_checkout =
            crate::core::project_has_checkout(&self.snapshot.projects, &req.repository);
        crate::core::prove_slurm_cairn_dag_plan(
            &auth,
            &crate::core::SlurmCairnDagInput {
                candidates: &candidates,
                repository: &req.repository,
                root_change_id: req.root_change_id.as_deref(),
                project_has_checkout: has_checkout,
                agent_kind: req.agent_kind.as_deref(),
                partition: req.partition.as_deref(),
                cpus: req.cpus,
                memory_mb: req.memory_mb,
                time_limit_minutes: req.time_limit_minutes,
                slurm: readiness.as_ref(),
            },
        )
        .map_err(|b| b.reason())
    }

    pub(crate) fn prove_slurm_cairn_dag_launch_for(
        &self,
        repository: &str,
        root_change_id: Option<&str>,
    ) -> Result<crate::core::VerifiedSlurmCairnDagLaunch, String> {
        let mut form = self.slurm_cairn_dag_form.clone();
        form.repository = repository.to_owned();
        form.root_change_id = root_change_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        form.dry_run = false;
        let req = crate::core::build_slurm_cairn_dag_launch_request(&form)?;
        let auth = self.caller_auth_context();
        let candidates = crate::core::cairn_launch_candidates(&self.snapshot.cairn_changes);
        let readiness =
            crate::core::slurm_readiness_from_status(self.snapshot.slurm_status.as_ref());
        let has_checkout =
            crate::core::project_has_checkout(&self.snapshot.projects, &req.repository);
        crate::core::prove_slurm_cairn_dag_launch(
            &auth,
            &crate::core::SlurmCairnDagInput {
                candidates: &candidates,
                repository: &req.repository,
                root_change_id: req.root_change_id.as_deref(),
                project_has_checkout: has_checkout,
                agent_kind: req.agent_kind.as_deref(),
                partition: req.partition.as_deref(),
                cpus: req.cpus,
                memory_mb: req.memory_mb,
                time_limit_minutes: req.time_limit_minutes,
                slurm: readiness.as_ref(),
            },
        )
        .map_err(|b| b.reason())
    }

    pub(crate) fn prove_merge_train_enqueue_form(
        &self,
    ) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        let actor = self.active_actor_label();
        crate::core::validate_merge_train_enqueue_form(
            &auth,
            self.snapshot.merge_train.as_ref(),
            &self.mq_enqueue_form,
            actor.as_deref(),
            crate::client::unix_now_ms(),
        )
    }

    pub(crate) fn prove_merge_train_reorder_input(
        &self,
        pr_number: u64,
    ) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        let actor = self.active_actor_label().unwrap_or_default();
        let new_pos = self
            .mq_reorder_pos_input
            .trim()
            .parse::<u64>()
            .map_err(|_| "Enter a valid positive queue position.".to_owned())?;
        let Some(mt) = &self.snapshot.merge_train else {
            return Err("Merge train status is unavailable.".to_owned());
        };
        let queue_len = u64::try_from(mt.queue.len())
            .map_err(|_| "Merge train queue length exceeds representable range.".to_owned())?;
        let current_pos = match mt
            .queue
            .iter()
            .position(|entry| entry.pr_number == pr_number)
        {
            Some(idx) => Some(
                u64::try_from(idx)
                    .ok()
                    .and_then(|pos| pos.checked_add(1))
                    .ok_or_else(|| "Merge train queue position overflow.".to_owned())?,
            ),
            None => None,
        };
        let witness = crate::core::prove_merge_train_reorder(
            &auth,
            &kiln_fleet_core::action_witnesses::MergeTrainReorderInput {
                actor: &actor,
                pr_number,
                current_position: current_pos,
                new_position: new_pos,
                queue_len,
            },
        )
        .map_err(|b| b.reason())?;
        Ok(crate::core::PendingMutation::MergeTrainReorder { witness })
    }

    pub(crate) fn prove_merge_train_eject(
        &self,
        pr_number: u64,
    ) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        let actor = self.active_actor_label().unwrap_or_default();
        let reason = crate::core::normalize_merge_train_dequeue_reason(&self.mq_eject_reason)?;
        let witness = crate::core::prove_merge_train_dequeue(&auth, &actor, pr_number)
            .map_err(|b| b.reason())?;
        let (should_cancel_in_flight, active_batch_id) = self
            .snapshot
            .merge_train
            .as_ref()
            .and_then(|mt| {
                crate::core::project_merge_queue_rows(mt)
                    .into_iter()
                    .find(|r| r.entry.pr_number == pr_number)
            })
            .map_or((false, None), |row| {
                (row.will_unwind_on_eject, row.batch_id)
            });
        Ok(crate::core::PendingMutation::MergeTrainDequeue {
            witness,
            reason,
            cancels_in_flight: should_cancel_in_flight,
            active_batch_id,
        })
    }

    pub(crate) fn prove_egglog_remote_action(
        &self,
    ) -> Result<crate::core::VerifiedEgglogRemoteProof, String> {
        let payload = self
            .egglog_editor
            .as_ref()
            .map(iced::widget::text_editor::Content::text)
            .unwrap_or_default();
        crate::core::prove_egglog_remote_proof(&self.url, &payload, self.egglog_inflight)
            .map_err(|b| b.reason())
    }
}
