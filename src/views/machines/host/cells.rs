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

    /// Drift chip with the age of the current drift episode (`DRIFTED 4m`),
    /// resolving to `SYNCED` whenever `fleet_pulse` confirms `config_synced == true`.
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
        let pulse_synced = self
            .snapshot
            .host_pulse(&machine.name)
            .is_some_and(crate::core::HostPulseSummary::is_synced);
        let aged = |base: &str| match self.hud.telemetry.drift_age_label(&machine.name, now_ms) {
            Some(age) => format!("{base} {age}"),
            None => base.to_owned(),
        };
        let (label, tone) = match state.as_deref() {
            Some("in_sync") => ("SYNCED".to_owned(), crate::theme::SignalTone::Success),
            Some("drifted") if pulse_synced => {
                ("SYNCED".to_owned(), crate::theme::SignalTone::Success)
            }
            Some("drifted") => (aged("DRIFTED"), crate::theme::SignalTone::Warning),
            Some("degraded") => (aged("DEGRADED"), crate::theme::SignalTone::Danger),
            _ => ("DRIFT: UNKNOWN".to_owned(), crate::theme::SignalTone::Queued),
        };
        crate::views::signal_badge(p, tone, label)
    }

    /// Real active agent count from `fleet_pulse.hosts` when available, falling back to
    /// explicit slot occupancy (`0/0 NO SLOTS` for unconfigured offline hosts).
    pub(super) fn ledger_slots_text<'a>(
        &self,
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        if let Some(hp) = self.snapshot.host_pulse(&machine.name)
            && !(machine.cap_slots == 0 && !hp.ready && hp.active_agents == 0)
        {
            let color = if hp.active_agents > 0 {
                p.info
            } else {
                p.muted_foreground
            };
            return iced::widget::text(format!("{} ACTIVE", hp.active_agents))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(color)
                .wrapping(iced::widget::text::Wrapping::None)
                .into();
        }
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

    /// Click-to-copy revision chip: renders a single crisp rev pill (`751af871`) when
    /// `observed == desired` (or their 8-char prefixes match), and `observed->desired`
    /// only when genuinely behind; a blank cell when no revision data was reported.
    pub(super) fn ledger_rev_chip<'a>(
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
    ) -> iced::Element<'a, crate::shell::Message> {
        match machine
            .drift_detail
            .as_deref()
            .and_then(format_ledger_rev_chip)
        {
            Some((label, full)) => crate::views::chrome::copy_chip(p, label, full),
            None => iced::widget::Space::new(iced::Length::Shrink, iced::Length::Shrink).into(),
        }
    }
}

/// Format `(chip_label, copy_text)` for the host ledger revision cell.
///
/// Collapses matching revisions (or matching 8-character prefixes) into a single
/// crisp pill (`751af871`) so in-sync hosts never show `751af871->751af871`.
fn format_ledger_rev_chip(detail: &str) -> Option<(String, String)> {
    let (observed, desired) = parse_detail_revs(detail)?;
    let obs_short: String = observed.chars().take(REV_CHARS).collect();
    match desired {
        Some(des) => {
            let des_short: String = des.chars().take(REV_CHARS).collect();
            if observed.eq_ignore_ascii_case(des) || obs_short.eq_ignore_ascii_case(&des_short) {
                Some((obs_short, observed.to_owned()))
            } else {
                Some((format!("{obs_short}->{des_short}"), format!("{observed}->{des}")))
            }
        }
        None => Some((obs_short, observed.to_owned())),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_rev_chip_collapses_matching_revs_and_shows_arrow_when_behind() {
        assert_eq!(
            format_ledger_rev_chip("rev 751af871abcd->751af871abcd gen 42"),
            Some(("751af871".to_owned(), "751af871abcd".to_owned()))
        );
        assert_eq!(
            format_ledger_rev_chip("rev 751af871aaaa->751af871bbbb gen 42"),
            Some(("751af871".to_owned(), "751af871aaaa".to_owned()))
        );
        assert_eq!(
            format_ledger_rev_chip("rev 751af871->99ab0012 gen 42"),
            Some((
                "751af871->99ab0012".to_owned(),
                "751af871->99ab0012".to_owned(),
            ))
        );
        assert_eq!(
            format_ledger_rev_chip("rev 751af871abcdef gen 42"),
            Some(("751af871".to_owned(), "751af871abcdef".to_owned()))
        );
        assert_eq!(format_ledger_rev_chip("no-rev-here"), None);
    }
}
