//! Right-edge 316px docked tactical inspector drawer for any selected factory entity.

mod detail;

impl crate::shell::CockpitApp {
    pub(super) fn render_factory_inspector<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        entity: &'a crate::core::factory::EntityId,
        now_ms: u64,
    ) -> iced::Element<'a, crate::shell::Message> {
        let (title, body, jump_tab) = match entity {
            crate::core::factory::EntityId::Machine(host) => (
                format!("HOST · {host}"),
                self.inspect_machine_body(p, host, now_ms),
                crate::core::CockpitTab::Machines,
            ),
            crate::core::factory::EntityId::OperatorInbox => (
                "OPERATOR INBOX".to_owned(),
                detail::inbox_body(self, p),
                crate::core::CockpitTab::Inbox,
            ),
            crate::core::factory::EntityId::WorkBuffer => (
                "WORK BUFFER".to_owned(),
                detail::work_body(self, p),
                crate::core::CockpitTab::Work,
            ),
            crate::core::factory::EntityId::ClaimBus => (
                "CLAIM AUTHORITY".to_owned(),
                detail::claims_body(self, p),
                crate::core::CockpitTab::Claims,
            ),
            crate::core::factory::EntityId::CairnForge => (
                "CAIRN FORGE".to_owned(),
                detail::cairn_body(self, p),
                crate::core::CockpitTab::Cairn,
            ),
            crate::core::factory::EntityId::SlurmPartition(part) => (
                format!("SLURM · {part}"),
                detail::slurm_body(self, p, part),
                crate::core::CockpitTab::Work,
            ),
            crate::core::factory::EntityId::MergeTrain => (
                "MERGE TRAIN".to_owned(),
                detail::merge_body(self, p),
                crate::core::CockpitTab::MergeQueue,
            ),
            crate::core::factory::EntityId::MainTrunk => (
                "MAIN TRUNK".to_owned(),
                detail::trunk_body(self, p),
                crate::core::CockpitTab::Cairn,
            ),
        };

        let header = iced::widget::row![
            iced::widget::text(title)
                .font(crate::views::FONT_MONO_BOLD)
                .size(11)
                .color(p.foreground)
                .width(iced::Length::Fill),
            iced::widget::button(
                iced::widget::text("X")
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
            )
            .style(crate::theme::ghost_button_style(p))
            .padding([2, 6])
            .on_press(crate::shell::Message::Ui(
                crate::shell::UiMsg::FactorySelect(None),
            )),
        ]
        .align_y(iced::Alignment::Center);

        let open_btn = iced::widget::button(
            iced::widget::text(format!(
                "OPEN {} VIEW ->",
                crate::core::module_spec(jump_tab).short_label
            ))
            .font(crate::views::FONT_MONO_BOLD)
            .size(10),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([5, 10])
        .width(iced::Length::Fill)
        .on_press(crate::shell::Message::SelectTab(jump_tab));

        let panel = iced::widget::column![
            header,
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            body,
            iced::widget::horizontal_rule(1).style(crate::theme::hairline_rule_style(p)),
            open_btn,
        ]
        .spacing(8)
        .padding(12)
        .width(iced::Length::Fixed(316.0));

        iced::widget::container(panel)
            .style(crate::theme::framed_panel_style(p))
            .into()
    }

    fn inspect_machine_body<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        host: &str,
        now_ms: u64,
    ) -> iced::Element<'a, crate::shell::Message> {
        let Some(machine) = self.snapshot.machines.iter().find(|m| m.name == host) else {
            return detail::muted_line(p, "Host no longer in snapshot.");
        };
        let auth = self.caller_auth_context();
        let unavailable = crate::core::unavailable_machine_names(&self.snapshot.machines);
        let is_paused = machine.pause_reason.is_some();
        let is_degraded = crate::core::machine_is_degraded(machine);
        let pause_msg = if is_paused {
            crate::core::prove_machine_resume(&auth, &machine.name, is_degraded)
                .ok()
                .map(|w| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::ResumeMachine { witness: w },
                    )
                })
        } else {
            crate::core::prove_machine_pause(&auth, &machine.name, &[], &unavailable)
                .ok()
                .map(|w| {
                    crate::shell::Message::RequestMutation(
                        crate::core::PendingMutation::PauseMachine {
                            witness: w,
                            reason: "kiln-cockpit-gui operator pause".to_owned(),
                        },
                    )
                })
        };
        let drain_msg = crate::core::prove_machine_drain(&auth, &machine.name, !machine.draining)
            .ok()
            .map(|w| {
                crate::shell::Message::RequestMutation(
                    crate::core::PendingMutation::DrainMachine { witness: w },
                )
            });

        let mut col = iced::widget::column![
            iced::widget::text(format!(
                "SLOTS {} · CONDITIONS {}",
                crate::core::upgrade::format_slots_label(machine),
                machine.conditions.len()
            ))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
        ]
        .spacing(6);

        if let Some(detail_txt) = &machine.drift_detail {
            let age = self
                .hud
                .telemetry
                .drift_age_label(&machine.name, now_ms)
                .map_or_else(String::new, |a| format!(" ({a})"));
            col = col.push(crate::views::chrome::copy_chip(
                p,
                format!("{}{age}", crate::core::abbreviate_id(detail_txt, 26)),
                detail_txt.clone(),
            ));
        }

        if let (Some(cpu), Some(mem)) = (machine.cpu_pct, machine.mem_pct) {
            let cpu_f = u16::try_from(cpu).map_or(100.0, f32::from);
            let mem_f = u16::try_from(mem).map_or(100.0, f32::from);
            let cpu_hist = self.hud.telemetry.cpu_series(&machine.name);
            let mem_hist = self.hud.telemetry.mem_series(&machine.name);
            col = col
                .push(detail::spark_row(p, "CPU", cpu_f, cpu_hist))
                .push(detail::spark_row(p, "RAM", mem_f, mem_hist));
        }

        let actions = iced::widget::row![
            iced::widget::button(
                iced::widget::text(if is_paused { "RESUME" } else { "PAUSE" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
            )
            .style(crate::theme::secondary_button_style(p))
            .padding([5, 10])
            .width(iced::Length::Fill)
            .on_press_maybe(pause_msg),
            iced::widget::button(
                iced::widget::text(if machine.draining { "UNDRAIN" } else { "DRAIN" })
                    .font(crate::views::FONT_MONO_BOLD)
                    .size(10),
            )
            .style(crate::theme::danger_button_style(p))
            .padding([5, 10])
            .width(iced::Length::Fill)
            .on_press_maybe(drain_msg),
        ]
        .spacing(6);

        col.push(actions).into()
    }
}
