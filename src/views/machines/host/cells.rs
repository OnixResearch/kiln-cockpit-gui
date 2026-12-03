//! Ledger status, drift-age, explicit slot, and click-to-copy revision cells.

/// Abbreviated revision width for the ledger rev chip.
const REV_CHARS: usize = 8;

impl crate::shell::CockpitApp {
    /// Operational status chip (paused/draining take precedence over health).
    pub(super) fn ledger_status_chip<'a>(
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        let (label, tone) = if machine.pause_reason.is_some() {
            ("PAUSED", crate::theme::SignalTone::Warning)
        } else if machine.draining {
            ("DRAINING", crate::theme::SignalTone::Warning)
        } else if machine.overloaded {
            ("OVERLOADED", crate::theme::SignalTone::Danger)
        } else if machine.health.eq_ignore_ascii_case("available") {
            ("AVAILABLE", crate::theme::SignalTone::Success)
        } else {
            ("UNAVAILABLE", crate::theme::SignalTone::Danger)
        };
        crate::views::signal_badge(p, tone, label.to_owned())
    }

    /// Drift chip with the age of the current drift episode (`DRIFTED 4m`).
    pub(super) fn ledger_drift_chip<'a>(
        &self,
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
        now_ms: u64,
    ) -> iced::Element<'a, crate::shell::Message> {
        let state = machine
            .drift_state
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase());
        let aged = |base: &str| match self.hud.telemetry.drift_age_label(&machine.name, now_ms) {
            Some(age) => format!("{base} {age}"),
            None => base.to_owned(),
        };
        let (label, tone) = match state.as_deref() {
            Some("in_sync") => ("IN_SYNC".to_owned(), crate::theme::SignalTone::Success),
            Some("drifted") => (aged("DRIFTED"), crate::theme::SignalTone::Warning),
            Some("degraded") => (aged("DEGRADED"), crate::theme::SignalTone::Danger),
            _ => ("DRIFT: UNKNOWN".to_owned(), crate::theme::SignalTone::Queued),
        };
        crate::views::signal_badge(p, tone, label)
    }

    /// Explicit `free/cap FREE` slot label; amber when every configured slot is busy.
    pub(super) fn ledger_slots_text<'a>(
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_saturated = machine.cap_slots > 0 && machine.free_slots == 0;
        iced::widget::text(crate::core::upgrade::format_slots_label(machine))
            .font(crate::views::FONT_MONO)
            .size(10)
            .color(if is_saturated {
                p.warning
            } else {
                p.muted_foreground
            })
            .wrapping(iced::widget::text::Wrapping::None)
            .into()
    }

    /// Click-to-copy `observed->desired` revision chip; a blank cell when no revision
    /// data was reported for this host.
    pub(super) fn ledger_rev_chip<'a>(
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        match machine.drift_detail.as_deref().and_then(parse_detail_revs) {
            Some((observed, Some(desired))) => crate::views::chrome::copy_chip(
                p,
                format!(
                    "{}->{}",
                    crate::core::abbreviate_id(observed, REV_CHARS),
                    crate::core::abbreviate_id(desired, REV_CHARS)
                ),
                format!("{observed}->{desired}"),
            ),
            Some((observed, None)) => crate::views::chrome::copy_chip(
                p,
                crate::core::abbreviate_id(observed, REV_CHARS),
                observed.to_owned(),
            ),
            None => iced::widget::Space::new(iced::Length::Shrink, iced::Length::Shrink).into(),
        }
    }
}

/// Extract `(observed, desired)` revisions from the core drift detail line
/// (`rev <obs>-><exp> gen …` when drifted, `rev <rev> gen …` when in sync).
fn parse_detail_revs(detail: &str) -> Option<(&str, Option<&str>)> {
    let token = detail.trim().strip_prefix("rev ")?.split_whitespace().next()?;
    match token.split_once("->") {
        Some((observed, desired)) if !observed.is_empty() && !desired.is_empty() => {
            Some((observed, Some(desired)))
        }
        Some(_) => None,
        None if !token.is_empty() => Some((token, None)),
        None => None,
    }
}
