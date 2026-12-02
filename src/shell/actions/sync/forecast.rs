//! Remediation dry-run, compute autoscale planning, and claim session renewal handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_preview_remediation(&mut self) -> iced::Task<crate::shell::Message> {
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        self.notice = Some("Running read-only remediation dry-run...".to_owned());
        let payload = serde_json::json!({
            "report": {
                "repository": "onixresearch/kiln",
                "branch": "main",
                "revision": "HEAD",
                "candidate_id": "cockpit-dry-run",
                "source": { "kind": "nix_eval" },
                "error_summary": "cockpit dry-run remediation probe"
            }
        });
        crate::shell::entry::async_task(
            async move { crate::client::fetch_remediation_plan(&url, payload).await },
            move |res| crate::shell::Message::RemediationPreviewed(ep_gen, res),
        )
    }

    pub(crate) fn on_remediation_previewed(
        &mut self,
        ep_gen: u64,
        res: Result<crate::core::RemediationPreview, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        match res {
            Ok(preview) => {
                self.notice = Some(format!(
                    "Remediation dry-run: {} ({})",
                    preview.action,
                    crate::core::abbreviate_id(&preview.fingerprint, 12),
                ));
                self.remediation_preview = Some(preview);
            }
            Err(err) => {
                self.notice = Some(format!("Remediation dry-run unavailable: {err}"));
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_plan_compute_scale(&mut self) -> iced::Task<crate::shell::Message> {
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        let provider = crate::core::compute_provider_wire_str(self.compute_scale_provider);
        let (queue_depth, active_workers, idle_workers, pressure_permille) =
            crate::shell::entry::live_scale_observation(&self.snapshot);
        self.notice = Some(format!(
            "Running read-only compute autoscale plan ({provider})..."
        ));
        let payload = crate::core::build_compute_scale_payload(&crate::core::ComputeScaleInput {
            pool_id: crate::core::DEFAULT_AUTOSCALE_POOL_ID,
            provider,
            min_workers: crate::core::DEFAULT_AUTOSCALE_MIN_WORKERS,
            max_workers: crate::core::DEFAULT_AUTOSCALE_MAX_WORKERS,
            queue_depth,
            active_workers,
            idle_workers,
            pressure_permille,
        });
        crate::shell::entry::async_task(
            async move { crate::client::fetch_compute_scale_plan(&url, payload).await },
            move |res| crate::shell::Message::ComputeScalePlanned(ep_gen, res),
        )
    }

    pub(crate) fn on_compute_scale_planned(
        &mut self,
        ep_gen: u64,
        res: Result<crate::core::AutoscaleDecisionView, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        match res {
            Ok(decision) => {
                self.notice = Some(format!(
                    "Scale plan [{}]: {} ({} -> {}, delta {})",
                    decision.pool_id,
                    decision.action,
                    decision.current_workers,
                    decision.target_workers,
                    decision.delta
                ));
                self.autoscale_decision = Some(decision);
            }
            Err(err) => {
                self.notice = Some(format!("Scale plan unavailable: {err}"));
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_request_renew_session(
        &mut self,
        explicit_session: Option<String>,
    ) -> iced::Task<crate::shell::Message> {
        match self.prove_renew_session(explicit_session.as_deref()) {
            Ok(mutation) => {
                if let crate::core::PendingMutation::RenewSession { witness, .. } = &mutation {
                    self.claim_renew_session_input = witness.as_inner().session.clone();
                }
                self.request_mutation(mutation)
            }
            Err(err) => {
                self.notice = Some(err);
                iced::Task::none()
            }
        }
    }
}
