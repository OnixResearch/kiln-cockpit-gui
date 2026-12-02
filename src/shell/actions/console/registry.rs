//! Herdr connection selection, window list loading, registration, and removal handlers.

impl crate::shell::CockpitApp {
    pub(crate) fn on_select_hc_connection(
        &mut self,
        next_id: String,
    ) -> iced::Task<crate::shell::Message> {
        let effective = crate::core::effective_hc_connections(&self.snapshot.hc_connections);
        let target = crate::core::resolve_active_hc_connection(&next_id, &effective);
        self.active_hc_connection = target.clone();
        if self
            .rio_session
            .as_ref()
            .is_some_and(|s| !s.connection_id.eq_ignore_ascii_case(&target))
        {
            self.detach_rio_session();
        }
        let badge = crate::core::format_hc_connection_header_badge(&target, &effective);
        self.notice = Some(format!("Switched terminal view to {badge}; loading panes…"));
        self.refresh_panes_for_active_connection()
    }

    pub(crate) fn on_hc_windows_loaded(
        &mut self,
        ep_gen: u64,
        conn_id: String,
        res: Result<
            (
                Vec<crate::core::PaneRow>,
                std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
            ),
            String,
        >,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen || !conn_id.eq_ignore_ascii_case(&self.active_hc_connection)
        {
            return iced::Task::none();
        }
        match res {
            Ok((panes, pane_meta)) => {
                let count = panes.len();
                self.snapshot.panes = panes;
                self.snapshot.pane_meta = pane_meta;
                let badge = crate::core::format_hc_connection_header_badge(
                    &conn_id,
                    &self.snapshot.hc_connections,
                );
                self.notice = Some(format!("{badge}: {count} pane(s) loaded."));
            }
            Err(err) => {
                self.notice = Some(format!("Failed to load panes for '{conn_id}': {err}"));
            }
        }
        iced::Task::none()
    }

    pub(crate) fn on_submit_hc_register(&mut self) -> iced::Task<crate::shell::Message> {
        match self.prove_hc_register_form() {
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

    pub(crate) fn on_request_remove_hc(
        &mut self,
        id: String,
        label: String,
    ) -> iced::Task<crate::shell::Message> {
        match self.prove_hc_remove(&id, &label) {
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
