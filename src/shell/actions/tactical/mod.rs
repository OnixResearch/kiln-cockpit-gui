//! Tactical HUD wiring: the `update` wrapper (telemetry, audit, route and ARIA sync),
//! nested [`UiMsg`] dispatch, and the palette, keymap, log, and inbox handlers.

mod intent;
pub(crate) mod keys;
mod ledger;
pub(crate) mod logs;
mod palette;
pub(crate) mod panel;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod suite;

pub use intent::UiMsg;

/// Side effect the `update` wrapper applies around one dispatched message.
enum Effect {
    None,
    Snapshot,
    Confirm,
    Tick,
    Finished(crate::core::upgrade::AuditOutcome, String, Option<u64>),
}

impl crate::shell::CockpitApp {
    fn effect_of(&self, message: &crate::shell::Message) -> Effect {
        match message {
            crate::shell::Message::SnapshotLoaded(g, _)
            | crate::shell::Message::SnapshotChecked(g, _)
            | crate::shell::Message::WatchChecked(g, _)
                if *g == self.endpoint_gen =>
            {
                Effect::Snapshot
            }
            crate::shell::Message::ConfirmMutation => Effect::Confirm,
            crate::shell::Message::Tick => Effect::Tick,
            crate::shell::Message::MutationFinished(g, res) if *g == self.endpoint_gen => {
                let (outcome, detail, rv) = match res {
                    Ok(done) => (
                        crate::core::upgrade::AuditOutcome::Succeeded,
                        done.message.clone(),
                        None,
                    ),
                    Err(crate::client::MutationError::Conflict(banner)) => (
                        crate::core::upgrade::AuditOutcome::Conflict,
                        banner.title.clone(),
                        banner.current_rv,
                    ),
                    Err(crate::client::MutationError::Message(err)) => (
                        crate::core::upgrade::AuditOutcome::Failed,
                        err.clone(),
                        None,
                    ),
                };
                Effect::Finished(outcome, detail, rv)
            }
            _ => Effect::None,
        }
    }

    /// Top-level `iced` update: dispatch, then record telemetry and audit outcomes and
    /// sync the browser hash route and ARIA live region.
    pub(crate) fn update(
        &mut self,
        message: crate::shell::Message,
    ) -> iced::Task<crate::shell::Message> {
        let is_frame = matches!(message, crate::shell::Message::Frame(_));
        let effect = self.effect_of(&message);
        if matches!(effect, Effect::Confirm) {
            self.stage_audit_meta();
        }
        let mut task = self.dispatch(message);
        match effect {
            Effect::Snapshot => {
                self.hud
                    .telemetry
                    .record_snapshot(&self.snapshot.machines, self.snapshot.observed_at_ms);
                self.hud.deck_summary = crate::core::factory::summarize_deck(&self.snapshot);
                if self.hud.deck_focus.is_none() {
                    self.hud.deck_focus =
                        crate::core::factory::resolve_default_focus(&self.snapshot);
                }
                self.flush_awaiting_audit(Some(self.snapshot.head_rv));
                if let Some(stream) = self.arm_event_stream(self.endpoint_gen) {
                    task = iced::Task::batch([task, stream]);
                }
            }
            Effect::Finished(outcome, detail, rv) => self.close_audit_entry(outcome, detail, rv),
            Effect::Tick => {
                if !self.hud.chord_armed(crate::client::unix_now_ms()) {
                    self.hud.chord = crate::core::upgrade::KeyChordState::default();
                }
            }
            Effect::Confirm | Effect::None => {}
        }
        if !is_frame {
            self.sync_browser_surfaces();
        }
        task
    }

    pub(crate) fn on_ui(&mut self, msg: UiMsg) -> iced::Task<crate::shell::Message> {
        match msg {
            UiMsg::OpenPalette => self.open_palette(),
            UiMsg::ClosePalette => self.close_palette(),
            UiMsg::PaletteQueryChanged(q) => self.on_palette_query(q),
            UiMsg::PaletteMove(step) => self.on_palette_move(step),
            UiMsg::PaletteExecute(idx) => self.on_palette_execute(idx),
            UiMsg::PaletteSubmit => self.on_palette_execute(self.hud.palette_selected),
            UiMsg::ToggleHelp => self.set_none(|s| {
                s.hud.help_open = !s.hud.help_open;
                s.hud.palette_open = false;
            }),
            UiMsg::ToggleRail => self.set_none(|s| s.hud.rail_compact = !s.hud.rail_compact),
            UiMsg::ToggleDebug => self.set_none(|s| s.hud.debug_hud = !s.hud.debug_hud),
            UiMsg::CopyText { label, value } => self.copy_to_clipboard(&label, value),
            UiMsg::ToggleExpandHost(host) => self.set_none(|s| {
                let is_open = s.hud.expanded_host.as_deref() == Some(host.as_str());
                s.hud.expanded_host = (!is_open).then_some(host);
            }),
            UiMsg::ToggleExpandRisingTideRepo(repo) => self.set_none(|s| {
                let is_open = s.hud.expanded_rising_tide_repo.as_deref() == Some(repo.as_str());
                s.hud.expanded_rising_tide_repo = (!is_open).then_some(repo);
            }),
            UiMsg::ApplyRoute(route) => self.apply_route(route),
            UiMsg::LogSearchChanged(q) => self.on_log_search(q),
            UiMsg::LogToggleSection(id) => self.on_log_toggle_section(id),
            UiMsg::LogSelectLine(line) => self.on_log_select_line(line),
            UiMsg::LogCopyRange => self.on_log_copy_range(),
            UiMsg::LogCopyPermalink => self.on_log_copy_permalink(),
            UiMsg::LogScrollWindow(step) => self.on_log_scroll(step),
            UiMsg::DecisionDraftChanged { id, text } => self.set_none(|s| {
                let _previous = s.hud.decision_drafts.insert(id, text);
            }),
            UiMsg::SubmitDecisionAnswer { id, text } => self.on_submit_decision(&id, &text),
            UiMsg::AuditFilterChanged(q) => self.set_none(|s| s.hud.audit_filter = q),
            UiMsg::CopyAuditExport => {
                let export = self.hud.audit.format_export();
                self.copy_to_clipboard("audit log", export)
            }
            UiMsg::TogglePaneDiff => {
                self.set_none(|s| s.hud.pane_show_diff = !s.hud.pane_show_diff)
            }
            UiMsg::DeckSelect(focus) => self.on_deck_select(focus),
            UiMsg::DeckClearFocus => self.set_none(|s| s.hud.deck_focus = None),
            UiMsg::DeckSetWorkFilter(mode) => self.set_none(|s| s.hud.deck_work_filter = mode),
            UiMsg::DeckPanePreviewLoaded {
                ep_gen,
                machine,
                pane_id,
                result,
            } => self.on_deck_pane_preview(ep_gen, machine, pane_id, result),
        }
    }

    fn on_deck_select(
        &mut self,
        focus: crate::core::factory::DeckFocus,
    ) -> iced::Task<crate::shell::Message> {
        let pane_target = match &focus {
            crate::core::factory::DeckFocus::Pane { machine, pane_id } => {
                Some((machine.clone(), pane_id.clone()))
            }
            _ => None,
        };
        self.hud.deck_focus = Some(focus);
        let Some((machine, pane_id)) = pane_target else {
            return iced::Task::none();
        };
        let ep_gen = self.endpoint_gen;
        let url = self.url.clone();
        let conn = self.active_hc_connection.clone();
        let req_m = machine.clone();
        let req_p = pane_id.clone();
        self.hud.deck_pane_loading = true;
        crate::shell::entry::async_task(
            async move { crate::client::capture_pane(&url, &req_m, &req_p, &conn).await },
            move |result| {
                crate::shell::Message::Ui(UiMsg::DeckPanePreviewLoaded {
                    ep_gen,
                    machine: machine.clone(),
                    pane_id: pane_id.clone(),
                    result,
                })
            },
        )
    }

    fn on_deck_pane_preview(
        &mut self,
        ep_gen: u64,
        machine: String,
        pane_id: String,
        result: Result<crate::client::PaneCaptureResult, String>,
    ) -> iced::Task<crate::shell::Message> {
        if ep_gen != self.endpoint_gen {
            return iced::Task::none();
        }
        self.hud.deck_pane_loading = false;
        let lines = match result {
            Ok(cap) => crate::core::factory::trim_ansi_tail(&cap.text, 28),
            Err(err) => vec![format!("capture unavailable: {err}")],
        };
        self.hud.deck_pane_preview = Some((machine, pane_id, lines));
        iced::Task::none()
    }

    /// Copy `value` and toast `Copied <label>`.
    pub(crate) fn copy_to_clipboard(
        &mut self,
        label: &str,
        value: String,
    ) -> iced::Task<crate::shell::Message> {
        self.notice = Some(format!("Copied {label}"));
        iced::clipboard::write(value)
    }
}
