//! Session, Slurm submit, HC connection, work admit, and project enrollment proofs.

impl crate::shell::CockpitApp {
    pub(crate) fn prove_renew_session(
        &self,
        explicit_session: Option<&str>,
    ) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        let session_candidate = explicit_session
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                let trimmed = self.claim_renew_session_input.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
            .or_else(|| {
                crate::core::active_claim_sessions(&self.snapshot.claims, &self.snapshot.claim_meta)
                    .into_iter()
                    .next()
                    .map(|(sess, _)| sess)
            })
            .unwrap_or_else(String::new);
        let witness =
            crate::core::prove_session_renew(&auth, &session_candidate).map_err(|b| b.reason())?;
        let req = crate::core::build_renew_session_request(
            &witness.as_inner().session,
            None,
            Some(crate::core::CLAIM_RENEW_MINUTES),
        )?;
        Ok(crate::core::PendingMutation::RenewSession {
            witness,
            tool: req.tool,
            lease_minutes: req.lease_minutes,
        })
    }

    pub(crate) fn prove_slurm_submit_form(&self) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        let readiness =
            crate::core::slurm_readiness_from_status(self.snapshot.slurm_status.as_ref());
        let mut form = self.slurm_submit_form.clone();
        if form.partition.trim().is_empty()
            && let Some(default_part) = self
                .snapshot
                .slurm_status
                .as_ref()
                .and_then(|s| s.default_partition.as_deref())
        {
            form.partition = default_part.to_owned();
        }
        let req = crate::core::build_slurm_submit_request(&form, self.current_expected_rv())?;
        let witness = crate::core::prove_slurm_submit(
            &auth,
            readiness.as_ref(),
            &crate::core::SlurmSubmitInput {
                partition: Some(&req.partition),
                cpus: req.cpus,
                gpus: req.gpus,
                memory_mb: req.memory_mb,
                time_limit_minutes: req.time_limit_minutes,
                command: &req.command,
                job_label: req.job_label.as_deref(),
            },
        )
        .map_err(|b| b.reason())?;
        Ok(crate::core::PendingMutation::SubmitSlurmJob {
            witness,
            expected_rv: self.current_expected_rv(),
        })
    }

    pub(crate) fn prove_hc_register_form(&self) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        let request = crate::core::build_hc_connection_register_request(
            &self.hc_register_form,
            self.current_hc_expected_rv(),
        )?;
        let derived_id = crate::core::derive_hc_connection_id_from_label(&request.label);
        let host_target = self
            .hc_register_form
            .machine
            .trim()
            .chars()
            .next()
            .map(|_| self.hc_register_form.machine.trim())
            .or_else(|| {
                let s = self.hc_register_form.herdr_machine.trim();
                (!s.is_empty()).then_some(s)
            })
            .or_else(|| {
                let s = self.hc_register_form.socket_path.trim();
                (!s.is_empty()).then_some(s)
            })
            .or_else(|| (!auth.machine.trim().is_empty()).then_some(auth.machine))
            .unwrap_or("local");
        let static_ids: Vec<&str> = self
            .snapshot
            .hc_connections
            .iter()
            .filter(|c| !c.source.eq_ignore_ascii_case("dynamic"))
            .map(|c| c.id.as_str())
            .collect();
        let dynamic_count = self
            .snapshot
            .hc_connections
            .iter()
            .filter(|c| c.source.eq_ignore_ascii_case("dynamic"))
            .count();
        let witness = crate::core::prove_hc_connection_register(
            &auth,
            &derived_id,
            host_target,
            &static_ids,
            dynamic_count >= crate::core::MAX_USER_HC_CONNECTIONS,
        )
        .map_err(|b| b.reason())?;
        Ok(crate::core::PendingMutation::RegisterHcConnection { witness, request })
    }

    pub(crate) fn prove_hc_remove(
        &self,
        id: &str,
        label: &str,
    ) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        let connections = crate::core::effective_hc_connections(&self.snapshot.hc_connections);
        let profile = crate::core::find_hc_connection_profile(id, &connections);
        let is_dynamic = profile.is_some_and(crate::core::is_removable_hc_connection);
        let owner = profile.map_or("", |p| p.owner.as_str());
        let witness = crate::core::prove_hc_connection_remove(&auth, id, is_dynamic, owner)
            .map_err(|b| b.reason())?;
        let request = crate::core::build_hc_connection_remove_request(
            &witness.as_inner().connection_id,
            self.current_hc_expected_rv(),
        )?;
        Ok(crate::core::PendingMutation::RemoveHcConnection {
            witness,
            request,
            label: label.to_owned(),
        })
    }

    pub(crate) fn prove_work_admit_form(&self) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        crate::core::validate_work_admit_form(&auth, &self.snapshot.projects, &self.work_admit_form)
    }

    pub(crate) fn prove_project_enroll_form(&self) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        crate::core::validate_project_enroll_form(
            &auth,
            &self.project_enroll_form,
            self.current_expected_rv(),
        )
    }
}
