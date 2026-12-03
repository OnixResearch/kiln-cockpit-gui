//! Command palette: ranked proof-gated entries, keyboard selection, and execution.

impl crate::shell::CockpitApp {
    /// Palette rows ranked against the current query (at most `PALETTE_LIMIT`).
    #[must_use]
    pub(crate) fn palette_matches(&self) -> Vec<crate::core::upgrade::PaletteEntry> {
        let auth = self.caller_auth_context();
        let unavailable = crate::core::unavailable_machine_names(&self.snapshot.machines);
        let entries = crate::core::upgrade::build_palette_entries(
            &self.snapshot,
            &self.modules,
            &auth,
            &unavailable,
        );
        crate::core::upgrade::filter_palette_entries(
            &entries,
            &self.hud.palette_query,
            super::panel::PALETTE_LIMIT,
        )
    }

    pub(super) fn open_palette(&mut self) -> iced::Task<crate::shell::Message> {
        self.hud.palette_open = true;
        self.hud.help_open = false;
        self.hud.palette_query.clear();
        self.hud.palette_selected = 0;
        self.hud.chord = crate::core::upgrade::KeyChordState::default();
        iced::widget::text_input::focus(super::keys::palette_input_id())
    }

    pub(super) fn close_palette(&mut self) -> iced::Task<crate::shell::Message> {
        self.hud.palette_open = false;
        self.hud.palette_query.clear();
        self.hud.palette_selected = 0;
        iced::Task::none()
    }

    pub(super) fn on_palette_query(&mut self, query: String) -> iced::Task<crate::shell::Message> {
        self.hud.palette_query = query;
        self.hud.palette_selected = 0;
        iced::Task::none()
    }

    pub(super) fn on_palette_move(&mut self, step: i8) -> iced::Task<crate::shell::Message> {
        let count = self.palette_matches().len();
        if count == 0 {
            self.hud.palette_selected = 0;
            return iced::Task::none();
        }
        let last = count - 1;
        let current = self.hud.palette_selected.min(last);
        self.hud.palette_selected = if step < 0 {
            if current == 0 { last } else { current - 1 }
        } else if current >= last {
            0
        } else {
            current + 1
        };
        iced::Task::none()
    }

    pub(super) fn on_palette_execute(&mut self, index: usize) -> iced::Task<crate::shell::Message> {
        let Some(entry) = self.palette_matches().into_iter().nth(index) else {
            return iced::Task::none();
        };
        let Some(action) = entry.action else {
            self.hud.palette_selected = index;
            self.notice = Some(format!(
                "{} — {}",
                entry.title,
                entry.blocked_reason.unwrap_or_else(|| "unavailable".to_owned())
            ));
            return iced::Task::none();
        };
        let _closed = self.close_palette();
        self.run_palette_action(action)
    }

    fn run_palette_action(
        &mut self,
        action: crate::core::upgrade::PaletteAction,
    ) -> iced::Task<crate::shell::Message> {
        match action {
            crate::core::upgrade::PaletteAction::SelectTab(tab) => self.select_tab(tab),
            crate::core::upgrade::PaletteAction::InspectHost(host) => {
                self.hud.expanded_host = Some(host);
                self.select_tab(crate::core::CockpitTab::Machines)
            }
            crate::core::upgrade::PaletteAction::InspectCairn { repo, change_id } => {
                self.apply_route(crate::core::upgrade::HashRoute {
                    cairn: Some((repo, change_id)),
                    ..crate::core::upgrade::HashRoute::for_tab(crate::core::CockpitTab::Cairn)
                })
            }
            crate::core::upgrade::PaletteAction::InspectSlurmJob(job) => {
                self.apply_route(crate::core::upgrade::HashRoute {
                    slurm_job: Some(job),
                    ..crate::core::upgrade::HashRoute::for_tab(crate::core::CockpitTab::Work)
                })
            }
            crate::core::upgrade::PaletteAction::Mutation(mutation) => {
                self.request_mutation(mutation)
            }
            crate::core::upgrade::PaletteAction::ToggleTheme => {
                self.set_none(|s| s.dark_mode = !s.dark_mode)
            }
            crate::core::upgrade::PaletteAction::ToggleRail => {
                self.set_none(|s| s.hud.rail_compact = !s.hud.rail_compact)
            }
            crate::core::upgrade::PaletteAction::ToggleDebug => {
                self.set_none(|s| s.hud.debug_hud = !s.hud.debug_hud)
            }
            crate::core::upgrade::PaletteAction::ToggleHelp => {
                self.set_none(|s| s.hud.help_open = !s.hud.help_open)
            }
            crate::core::upgrade::PaletteAction::RefreshNow => self.refresh_now(),
            crate::core::upgrade::PaletteAction::PlanAutoscale => self.on_plan_compute_scale(),
            crate::core::upgrade::PaletteAction::SyncAllCairns => self.on_sync_all_cairns(),
            crate::core::upgrade::PaletteAction::OpenModulesDrawer => {
                self.set_none(|s| s.modules_drawer_open = true)
            }
        }
    }
}
