//! Host drawer slot override controls, taints, and condition badges.

impl crate::shell::CockpitApp {
    pub(super) fn ledger_slot_override_row<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let (live_slot_override, effective_cap, is_slots_configurable) =
            self.resolve_machine_slot_state(machine);
        let dec_slots = effective_cap.saturating_sub(1);
        let inc_slots = effective_cap
            .saturating_add(1)
            .min(crate::core::MAX_MACHINE_SLOT_CAP);
        let prove_reconcile = || {
            crate::core::prove_live_policy_reload(
                auth,
                crate::core::LivePolicyReloadMode::Reconcile,
            )
            .ok()
        };
        let reload_witness_dec = (is_slots_configurable && effective_cap > 0)
            .then(prove_reconcile)
            .flatten();
        let reload_witness_inc = (is_slots_configurable
            && effective_cap < crate::core::MAX_MACHINE_SLOT_CAP)
            .then(prove_reconcile)
            .flatten();

        let slots_text = if is_slots_configurable {
            format!("SLOTS {}/{}", machine.free_slots, machine.cap_slots)
        } else {
            "SLOTS 0/0 (UNCONFIGURED)".to_owned()
        };
        let mut meta_row = iced::widget::row![
            iced::widget::text(slots_text)
                .font(crate::views::FONT_MONO)
                .size(11)
                .color(p.muted_foreground),
            Self::slot_adjust_button(p, "-1", &machine.name, dec_slots, reload_witness_dec),
            Self::slot_adjust_button(p, "+1", &machine.name, inc_slots, reload_witness_inc),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        if let Some(ov) = live_slot_override {
            meta_row = meta_row.push(crate::views::signal_badge(
                p,
                crate::theme::SignalTone::Info,
                format!("OVERRIDE:{ov}"),
            ));
        }

        meta_row
            .push(
                iced::widget::text(format!("taints={}", machine.taint_count))
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(if machine.taint_count > 0 {
                        p.warning
                    } else {
                        p.muted_foreground
                    }),
            )
            .into()
    }

    fn resolve_machine_slot_state(
        &self,
        machine: &crate::core::MachineRow,
    ) -> (Option<u32>, u32, bool) {
        let live_slot_override = self
            .live_policy
            .as_ref()
            .and_then(|lp| lp.machine_slot_overrides.get(&machine.name))
            .copied();
        let cap_u32 = match u32::try_from(machine.cap_slots) {
            Ok(val) => val,
            Err(_) => crate::core::MAX_MACHINE_SLOT_CAP,
        };
        let effective_cap = live_slot_override
            .unwrap_or(cap_u32)
            .min(crate::core::MAX_MACHINE_SLOT_CAP);
        let is_slots_configurable = machine.health.eq_ignore_ascii_case("available")
            || machine.cap_slots > 0
            || live_slot_override.is_some();
        (live_slot_override, effective_cap, is_slots_configurable)
    }

    fn slot_adjust_button<'a>(
        p: crate::theme::KilnPalette,
        label: &'static str,
        machine_name: &str,
        target_slots: u32,
        witness: Option<kiln_fleet_core::action_witnesses::VerifiedLivePolicyReload>,
    ) -> iced::Element<'a, crate::shell::Message> {
        let name_owned = machine_name.to_owned();
        iced::widget::button(
            iced::widget::text(label)
                .font(crate::views::FONT_MONO_BOLD)
                .size(10),
        )
        .style(crate::theme::secondary_button_style(p))
        .padding([3, 7])
        .on_press_maybe(witness.map(|w| {
            crate::shell::Message::RequestMutation(crate::core::PendingMutation::ReloadConfig {
                witness: w,
                machine_slot: Some((name_owned, target_slots)),
                autonomous_reconcile: None,
                auto_remediate: None,
                reload_from_disk: false,
            })
        }))
        .into()
    }

    pub(super) fn push_machine_conditions<'a>(
        &self,
        mut item: iced::widget::Column<'a, crate::shell::Message>,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
    ) -> iced::widget::Column<'a, crate::shell::Message> {
        let mut cond_items: Vec<iced::Element<'a, crate::shell::Message>> =
            Vec::with_capacity(machine.conditions.len() + 2);
        cond_items.push(
            iced::widget::text("CONDITIONS")
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
        for cond in &machine.conditions {
            cond_items.push(crate::views::signal_badge(
                p,
                crate::core::condition_signal_tone(cond),
                crate::core::format_condition_badge_label(cond),
            ));
        }
        if let Some(detail) = &machine.drift_detail {
            cond_items.push(
                iced::widget::text(detail)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
            );
        }
        item = item.push(
            crate::views::wrap_row(cond_items)
                .spacing(6.0)
                .line_spacing(4.0),
        );

        let cond_summary = crate::core::format_machine_conditions_summary(&machine.conditions);
        let has_attention = machine.conditions.iter().any(|c| {
            !c.reason.is_empty()
                && (!c.status.eq_ignore_ascii_case("true")
                    || c.kind.eq_ignore_ascii_case("degraded"))
        });
        if has_attention && !cond_summary.is_empty() {
            item = item.push(
                iced::widget::text(cond_summary)
                    .font(crate::views::FONT_MONO)
                    .size(11)
                    .color(p.warning),
            );
        }
        item
    }
}
