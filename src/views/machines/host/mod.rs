//! Individual enrolled host card composition, pause reason, and telemetry meters.

mod header;
mod meta;

impl crate::shell::CockpitApp {
    pub(in crate::views::machines) fn view_machine_card<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
        unavailable_hosts: &std::collections::BTreeSet<String>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let header = self.view_machine_card_header(p, machine, auth, unavailable_hosts);
        let meta_row = self.view_machine_card_meta(p, machine, auth);
        let mut item = iced::widget::column![header, meta_row].spacing(8);

        if !machine.conditions.is_empty() || machine.drift_detail.is_some() {
            item = self.push_machine_conditions(item, p, machine);
        }

        if let Some(reason) = &machine.pause_reason {
            let display_reason = if reason.trim().is_empty() {
                "(operator pause)"
            } else {
                reason.as_str()
            };
            item = item.push(
                iced::widget::text(format!("PAUSE REASON: {display_reason}"))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.warning),
            );
        }

        item = item.push(self.view_machine_meters(p, machine));

        iced::widget::container(item)
            .padding([14, 16])
            .width(iced::Length::Fill)
            .into()
    }

    fn view_machine_meters<'a>(
        &self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        if let (Some(cpu), Some(mem)) = (machine.cpu_pct, machine.mem_pct) {
            let smooth_cpu = self.gauges.display(&machine.name, "cpu", cpu);
            let smooth_mem = self.gauges.display(&machine.name, "mem", mem);
            let mut meters = iced::widget::row![
                crate::views::meter_block(p, "CPU", smooth_cpu),
                crate::views::meter_block(p, "RAM", smooth_mem),
            ]
            .spacing(18);
            if let Some(gpu) = machine.gpu_pct {
                let smooth_gpu = self.gauges.display(&machine.name, "gpu", gpu);
                meters = meters.push(crate::views::meter_block(p, "GPU", smooth_gpu));
            }
            meters.into()
        } else {
            iced::widget::text("NO PRESSURE SAMPLE RECEIVED")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .into()
        }
    }
}
