//! Cairn lifecycle mutation witness helpers on `CockpitApp`.

impl crate::shell::CockpitApp {
    pub(crate) fn prove_cairn_create_form(&self) -> Result<crate::core::PendingMutation, String> {
        let auth = self.caller_auth_context();
        crate::core::validate_cairn_create_form(
            &auth,
            &self.snapshot.projects,
            &self.snapshot.cairn_changes,
            &self.cairn_create_form,
        )
    }

    pub(crate) fn prove_cairn_artifact_save(&self) -> Result<crate::core::PendingMutation, String> {
        let Some((repo, change_id, is_inspected_archived)) = &self.cairn_inspected else {
            return Err("No Cairn change is currently open in the inspector.".to_owned());
        };
        let auth = self.caller_auth_context();
        let is_archived =
            *is_inspected_archived || self.cairn_detail.as_ref().is_some_and(|d| d.archived);
        let has_checkout = crate::core::project_has_checkout(&self.snapshot.projects, repo);
        let content = self.cairn_artifact_editor.text();
        let witness = crate::core::prove_cairn_artifact_update(
            &auth,
            &kiln_fleet_core::action_witnesses::CairnArtifactUpdateInput {
                repository: repo,
                change_id,
                project_has_checkout: has_checkout,
                archived: is_archived,
                artifact: self.cairn_artifact_tab.as_wire_str(),
                content: &content,
            },
        )
        .map_err(|b| b.reason())?;
        let expected_blake3 = self
            .cairn_detail
            .as_ref()
            .and_then(|d| d.artifact_blake3(self.cairn_artifact_tab));
        Ok(crate::core::PendingMutation::CairnUpdateArtifact {
            witness,
            expected_blake3,
        })
    }

    pub(crate) fn prove_cairn_add_dependency(
        &self,
    ) -> Result<crate::core::PendingMutation, String> {
        let Some((repo, change_id, is_inspected_archived)) = &self.cairn_inspected else {
            return Err("No Cairn change is currently open in the inspector.".to_owned());
        };
        let auth = self.caller_auth_context();
        let is_archived =
            *is_inspected_archived || self.cairn_detail.as_ref().is_some_and(|d| d.archived);
        let has_checkout = crate::core::project_has_checkout(&self.snapshot.projects, repo);
        let mut active_graph = crate::core::cairn_active_graph(&self.snapshot.cairn_changes, repo);
        if let Some(detail) = &self.cairn_detail
            && !detail.archived
            && detail.repository.eq_ignore_ascii_case(repo)
        {
            active_graph.insert(detail.change_id.clone(), detail.depends_on.clone());
        }
        let witness = crate::core::prove_cairn_depend(
            &auth,
            &crate::core::CairnDependInput {
                repository: repo,
                change_id,
                dependency: &self.cairn_depend_input,
                add: true,
                project_has_checkout: has_checkout,
                archived: is_archived,
                active_graph: &active_graph,
            },
        )
        .map_err(|b| b.reason())?;
        Ok(crate::core::PendingMutation::CairnDepend { witness })
    }

    pub(crate) fn prove_cairn_validate_target(
        &self,
        repository: &str,
        change_id: &str,
        archived_hint: Option<bool>,
    ) -> Result<crate::core::VerifiedCairnValidate, String> {
        let auth = self.caller_auth_context();
        let is_archived = archived_hint.unwrap_or_else(|| {
            self.cairn_detail
                .as_ref()
                .filter(|d| {
                    d.repository.eq_ignore_ascii_case(repository) && d.change_id == change_id
                })
                .map(|d| d.archived || d.stage.eq_ignore_ascii_case("archived"))
                .or_else(|| {
                    self.snapshot
                        .cairn_changes
                        .iter()
                        .find(|c| {
                            c.repository.eq_ignore_ascii_case(repository)
                                && c.change_id == change_id
                        })
                        .map(|c| c.archived || c.stage.eq_ignore_ascii_case("archived"))
                })
                .unwrap_or(false)
        });
        let has_checkout = crate::core::project_has_checkout(&self.snapshot.projects, repository);
        crate::core::prove_cairn_validate(&auth, repository, change_id, has_checkout, is_archived)
            .map_err(|b| b.reason())
    }

    pub(crate) fn prove_cairn_promote_inspector(
        &self,
    ) -> Result<crate::core::PendingMutation, String> {
        let Some((repo, change_id, is_inspected_archived)) = &self.cairn_inspected else {
            return Err("No Cairn change is currently open in the inspector.".to_owned());
        };
        let auth = self.caller_auth_context();
        let summary = self
            .snapshot
            .cairn_changes
            .iter()
            .find(|c| c.repository.eq_ignore_ascii_case(repo) && c.change_id == *change_id);
        let is_archived = *is_inspected_archived
            || self.cairn_detail.as_ref().is_some_and(|d| d.archived)
            || summary.is_some_and(|s| s.archived);
        let (has_validation_passed, task_done, task_total) =
            self.cairn_promote_gate_counts(summary);
        crate::core::validate_cairn_promote_inputs(
            &auth,
            &self.snapshot.projects,
            &crate::core::CairnPromoteValidationSpec {
                repository: repo,
                change_id,
                is_archived,
                has_validation_passed,
                task_done,
                task_total,
                priority_raw: &self.cairn_promote_form.priority,
                is_interactive: self.cairn_promote_form.interactive,
                permitted_paths_raw: &self.cairn_promote_form.permitted_paths,
                budget_attempts_raw: &self.cairn_promote_form.budget_attempts,
            },
        )
    }

    fn cairn_promote_gate_counts(
        &self,
        summary: Option<&crate::core::CairnChangeSummaryView>,
    ) -> (bool, u32, u32) {
        if let Some(detail) = &self.cairn_detail {
            let has_passed = crate::core::cairn_detail_structural_gates_pass(
                detail,
                self.cairn_validation.as_ref(),
                &self.snapshot.cairn_changes,
            );
            let total = detail
                .task_items
                .iter()
                .fold(0u32, |acc, _| acc.saturating_add(1));
            let done = detail
                .task_items
                .iter()
                .filter(|t| t.done)
                .fold(0u32, |acc, _| acc.saturating_add(1));
            if total > 0 {
                (has_passed, done, total)
            } else if let Some(s) = summary {
                (has_passed, s.task_done, s.task_total)
            } else {
                (has_passed, 0, 0)
            }
        } else if let Some(s) = summary {
            (
                crate::core::cairn_structural_gates_pass(s, &self.snapshot.cairn_changes),
                s.task_done,
                s.task_total,
            )
        } else {
            (false, 0, 0)
        }
    }

    pub(crate) fn prove_sync_all_cairns(
        &self,
    ) -> Result<crate::core::VerifiedProjectsSyncCairns, String> {
        let auth = self.caller_auth_context();
        crate::core::prove_projects_sync_cairns(&auth, self.snapshot.projects.len(), None)
            .map_err(|b| b.reason())
    }
}
