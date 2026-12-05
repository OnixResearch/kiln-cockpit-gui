//! Inline detail drawer under an expanded ledger row: conditions, drift detail,
//! slot overrides, taints, pause reason, and full CPU/RAM/GPU meters.

impl crate::shell::CockpitApp {
    /// Indented, hairline-framed detail block rendered below the expanded host row.
    pub(super) fn view_ledger_detail<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let mut item = iced::widget::column![self.ledger_slot_override_row(p, machine, auth)]
            .spacing(8);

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

        item = item.push(self.ledger_pressure_meters(p, machine));

        iced::widget::container(
            iced::widget::container(item)
                .padding([10, 14])
                .width(iced::Length::Fill)
                .style(move |_theme| {
                    crate::theme::container_style(
                        Some(iced::Background::Color(p.muted)),
                        None,
                        crate::theme::square_border(p.border, 1.0),
                        crate::theme::no_shadow(),
                    )
                }),
        )
        .padding(iced::Padding {
            top: 0.0,
            right: 12.0,
            bottom: 10.0,
            left: 30.0,
        })
        .width(iced::Length::Fill)
        .into()
    }

    /// Full smoothed CPU/RAM (and GPU when reported) meter blocks.
    fn ledger_pressure_meters<'a>(
        &self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        let (Some(cpu), Some(mem)) = (machine.cpu_pct, machine.mem_pct) else {
            return iced::widget::text("NO PRESSURE SAMPLE RECEIVED")
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .into();
        };
        let smooth_cpu = self.gauges.display(&machine.name, "cpu", cpu);
        let smooth_mem = self.gauges.display(&machine.name, "mem", mem);
        let mut meters = iced::widget::row![
            crate::views::meter_block(p, "CPU", smooth_cpu),
            crate::views::meter_block(p, "RAM", smooth_mem),
        ]
        .spacing(18);
        let gpu_sample = machine.gpu_pct.or_else(|| {
            self.snapshot
                .host_pulse(&machine.name)
                .and_then(|hp| hp.gpu_util_pct.map(u64::from))
        });
        if let Some(gpu) = gpu_sample {
            let smooth_gpu = self.gauges.display(&machine.name, "gpu", gpu);
            meters = meters.push(crate::views::meter_block(p, "GPU", smooth_gpu));
        }
        if let Some(vram_pct) = self
            .snapshot
            .host_pulse(&machine.name)
            .and_then(crate::core::HostPulseSummary::vram_util_pct)
        {
            meters = meters.push(crate::views::meter_block(p, "VRAM", f32::from(vram_pct)));
        }
        meters.into()
    }
}
