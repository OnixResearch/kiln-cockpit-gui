//! Egglog editor, remote proof dispatch, and local offline check handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_egglog_edited(
        &mut self,
        action: iced::widget::text_editor::Action,
    ) -> iced::Task<crate::shell::Message> {
        self.egglog_editor
            .get_or_insert_with(|| {
                iced::widget::text_editor::Content::with_text(crate::core::SAMPLE_EGGLOG_WORKFLOW)
            })
            .perform(action);
        iced::Task::none()
    }

    pub(crate) fn on_load_egglog_sample(
        &mut self,
        sample: &'static str,
    ) -> iced::Task<crate::shell::Message> {
        self.egglog_editor = Some(iced::widget::text_editor::Content::with_text(sample));
        self.egglog_output = None;
        self.notice = Some("Loaded Egglog proof sample.".to_owned());
        iced::Task::none()
    }

    pub(crate) fn on_run_egglog_remote(&mut self) -> iced::Task<crate::shell::Message> {
        if self.egglog_inflight {
            return iced::Task::none();
        }
        let payload = self
            .egglog_editor
            .get_or_insert_with(|| {
                iced::widget::text_editor::Content::with_text(crate::core::SAMPLE_EGGLOG_WORKFLOW)
            })
            .text();
        let proof = match crate::core::prove_egglog_remote_proof(
            &self.url,
            &payload,
            self.egglog_inflight,
        ) {
            Ok(p) => p,
            Err(block) => {
                let msg = if matches!(block, crate::core::ActionBlock::EndpointUnsupported) {
                    format!(
                        "Remote Egglog proof is REMOTE ONLY (served by kiln-web-service at {}/api/verify/egglog, not local kiln-fleet {}). Click OFFLINE CHECK to verify locally, or click SWITCH -> REMOTE.",
                        crate::core::DEFAULT_REMOTE_URL,
                        self.url
                    )
                } else if payload.trim().is_empty() {
                    "Egglog payload is empty — click WORKFLOW SAMPLE or MERGE SAMPLE, or enter proof JSON first.".to_owned()
                } else {
                    block.reason()
                };
                self.notice = Some(msg.clone());
                self.egglog_output = Some(msg);
                return iced::Task::none();
            }
        };
        self.egglog_inflight = true;
        let url = self.url.clone();
        let ep_gen = self.endpoint_gen;
        self.notice = Some("Verifying via /api/verify/egglog...".to_owned());
        crate::shell::entry::async_task(
            async move { crate::client::verify_egglog(&url, &proof).await },
            move |res| crate::shell::Message::EgglogFinished(ep_gen, res),
        )
    }

    pub(crate) fn on_run_egglog_offline(&mut self) -> iced::Task<crate::shell::Message> {
        let payload = self
            .egglog_editor
            .get_or_insert_with(|| {
                iced::widget::text_editor::Content::with_text(crate::core::SAMPLE_EGGLOG_WORKFLOW)
            })
            .text();
        if payload.trim().is_empty() {
            let msg = "Egglog payload is empty — click WORKFLOW SAMPLE or MERGE SAMPLE, or enter proof JSON first.".to_owned();
            self.notice = Some(msg.clone());
            self.egglog_output = Some(msg);
            return iced::Task::none();
        }
        match crate::core::verify_egglog_offline(&payload) {
            Ok(out) => {
                self.notice = Some("Local offline proof complete.".to_owned());
                self.egglog_output = Some(out);
            }
            Err(err) => {
                self.notice = Some(format!("Offline check: {err}"));
                self.egglog_output = Some(err);
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_egglog_finished(
        &mut self,
        ep_gen: u64,
        res: Result<String, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.egglog_inflight = false;
        match res {
            Ok(receipt) => {
                self.notice = Some("Proof receipt received.".to_owned());
                self.egglog_output = Some(receipt);
            }
            Err(err) => {
                let lower = err.to_ascii_lowercase();
                let display = if lower.contains("404") || lower.contains("no such route") {
                    format!(
                        "Endpoint does not serve /api/verify/egglog ({err}). Use OFFLINE CHECK locally or SWITCH -> REMOTE ({}).",
                        crate::core::DEFAULT_REMOTE_URL
                    )
                } else {
                    err
                };
                self.notice = Some(format!("Egglog error: {display}"));
                self.egglog_output = Some(display);
            }
        }
        iced::Task::none()
    }
}
