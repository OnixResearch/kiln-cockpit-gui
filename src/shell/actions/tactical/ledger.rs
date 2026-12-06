//! Mutation audit capture, decision answers, hash-route apply/sync, and ARIA announcements.

/// Leading `fence <digits>` number in a mutation summary, if any.
fn summary_fence(summary: &str) -> Option<u64> {
    let lower = summary.to_ascii_lowercase();
    let (_, rest) = lower.split_once("fence")?;
    let digits: String = rest
        .trim_start_matches([' ', ':', '#', '='])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// Split a confirmation summary (`PAUSE machine 'aspen3' …?`) into `(action, target)`.
fn summary_parts(summary: &str) -> (String, String) {
    let trimmed = summary.trim().trim_end_matches('?');
    let (action, target) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
    let target: String = target.trim().chars().take(96).collect();
    (action.to_ascii_uppercase(), target)
}

impl crate::shell::CockpitApp {
    /// Capture audit identity for the staged mutation about to be confirmed; skipped
    /// when the freshness guard will refuse the confirmation.
    pub(super) fn stage_audit_meta(&mut self) {
        let now_ms = crate::client::unix_now_ms();
        if self.pending.is_none()
            || crate::core::check_freshness(self.snapshot.observed_at_ms, now_ms).is_err()
        {
            return;
        }
        self.flush_awaiting_audit(None);
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        let summary = pending.summary();
        let (action, target) = summary_parts(&summary);
        let decision_id = match pending {
            crate::core::PendingMutation::AnswerDecision { witness } => {
                Some(witness.decision_id().to_owned())
            }
            _ => None,
        };
        self.hud.pending_audit_meta = Some(super::panel::PendingAuditMeta {
            actor: self
                .active_actor_label()
                .unwrap_or_else(|| "operator".to_owned()),
            action,
            target,
            fence: summary_fence(&summary),
            rv_before: self.last_watch_rv.max(self.snapshot.head_rv),
            decision_id,
        });
    }

    /// Close the in-flight audit record; successes wait for the next snapshot's RV.
    pub(super) fn close_audit_entry(
        &mut self,
        outcome: crate::core::upgrade::AuditOutcome,
        detail: String,
        rv_after: Option<u64>,
    ) {
        let Some(meta) = self.hud.pending_audit_meta.take() else {
            return;
        };
        let is_success = outcome == crate::core::upgrade::AuditOutcome::Succeeded;
        if is_success && let Some(id) = &meta.decision_id {
            let _cleared = self.hud.decision_drafts.remove(id);
        }
        let draft = crate::core::upgrade::AuditDraft {
            at_ms: crate::client::unix_now_ms(),
            actor: meta.actor,
            action: meta.action,
            target: meta.target,
            fence: meta.fence,
            rv_before: meta.rv_before,
            rv_after,
            outcome,
            detail,
        };
        if is_success {
            self.hud.audit_awaiting_rv = Some(draft);
        } else {
            let _seq = self.hud.audit.record(draft);
        }
    }

    /// Record a success held for its post-mutation RV (`None` when superseded).
    pub(super) fn flush_awaiting_audit(&mut self, rv_after: Option<u64>) {
        if let Some(draft) = self.hud.audit_awaiting_rv.take() {
            let _seq = self.hud.audit.record(crate::core::upgrade::AuditDraft {
                rv_after,
                ..draft
            });
        }
    }

    pub(super) fn on_submit_decision(
        &mut self,
        id: &str,
        text: &str,
    ) -> iced::Task<crate::shell::Message> {
        match crate::core::upgrade::prove_decision_answer(&self.caller_auth_context(), id, text) {
            Ok(witness) => {
                self.request_mutation(crate::core::PendingMutation::AnswerDecision { witness })
            }
            Err(reason) => {
                self.notice = Some(reason);
                iced::Task::none()
            }
        }
    }

    /// Current deep-linkable location for the browser hash.
    #[must_use]
    pub(crate) fn current_route(&self) -> crate::core::upgrade::HashRoute {
        let mut route = crate::core::upgrade::HashRoute::for_tab(self.tab);
        match self.tab {
            crate::core::CockpitTab::Machines => route.host.clone_from(&self.hud.expanded_host),
            crate::core::CockpitTab::Cairn => {
                route.cairn = self
                    .cairn_inspected
                    .as_ref()
                    .map(|(repo, change, _)| (repo.clone(), change.clone()));
            }
            crate::core::CockpitTab::Work
                if self.work_sub_view == crate::core::WorkQueueSubView::LiveSlurm =>
            {
                route.slurm_job.clone_from(&self.slurm_selected_job_id);
                route.log_lines = self.hud.log_range;
            }
            _ => {}
        }
        route
    }

    /// Navigate to `route`: tab, expanded host, inspected Cairn change, or Slurm job
    /// (Live Slurm sub-view) with its selected log range.
    pub(crate) fn apply_route(
        &mut self,
        route: crate::core::upgrade::HashRoute,
    ) -> iced::Task<crate::shell::Message> {
        let tab = self.modules.ensure_active_tab(route.tab);
        let mut tasks = vec![self.select_tab(tab)];
        if tab != route.tab {
            return iced::Task::batch(tasks);
        }
        if let Some(host) = route.host {
            self.hud.expanded_host = Some(host);
        }
        if let Some((repo, change)) = route.cairn {
            let is_open = self
                .cairn_inspected
                .as_ref()
                .is_some_and(|(r, c, _)| *r == repo && *c == change);
            if !is_open {
                tasks.push(self.inspect_cairn_change(repo, change, false));
            }
        }
        if let Some(job) = route.slurm_job {
            if self.slurm_selected_job_id.as_deref() != Some(job.as_str()) {
                tasks.push(self.select_slurm_job(job.clone()));
            }
            self.work_sub_view = crate::core::WorkQueueSubView::LiveSlurm;
            self.hud.reset_log_view(Some(job));
            self.hud.log_range = route.log_lines;
            if let Some(offset) = route
                .log_lines
                .and_then(|(start, _)| usize::try_from(start.saturating_sub(1)).ok())
            {
                self.hud.log_page_offset = offset;
            }
        }
        iced::Task::batch(tasks)
    }

    fn a11y_summary(&self) -> String {
        let view = crate::core::tab_label(self.tab);
        let status = if let Some(conflict) = &self.conflict_banner {
            format!(" Conflict: {}.", conflict.title)
        } else if let Some(pending) = &self.pending {
            format!(" Confirm: {} Press Enter to confirm, Escape to abort.", pending.summary())
        } else if let Some(notice) = &self.notice {
            format!(" {notice}")
        } else {
            String::new()
        };
        format!("{view} view.{status}")
    }

    /// Reset per-job log state, then push changed hash route / announcement to the browser.
    pub(super) fn sync_browser_surfaces(&mut self) {
        if self.slurm_selected_job_id != self.hud.log_job {
            let job = self.slurm_selected_job_id.clone();
            self.hud.reset_log_view(job);
        }
        let route = self.current_route();
        if self.hud.synced_route.as_ref() != Some(&route) {
            let push_entry = self.hud.synced_route.is_some();
            crate::shell::webnav::sync_browser_route_with_mode(&route, push_entry);
            self.hud.synced_route = Some(route);
        }
        let summary = self.a11y_summary();
        if summary != self.hud.announced {
            crate::shell::webnav::update_a11y_live_region(&summary);
            self.hud.announced = summary;
        }
    }
}
