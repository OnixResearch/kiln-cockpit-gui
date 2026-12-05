//! Dense 36px host ledger row composition and its optional inline detail drawer.
//!
//! Each row and the column-label strip are `responsive`, so columns drop by width tier
//! (REV first, then DRIFT/SLOTS/RAM) instead of crushing the action buttons.

mod actions;
mod cells;
mod drawer;
mod header;
mod meta;
mod pulse;

/// Fixed ledger row height so 20+ hosts fit above the fold.
const ROW_HEIGHT: f32 = 36.0;
/// Column-label strip height.
const HEADER_HEIGHT: f32 = 24.0;
/// Natural column widths; HOST takes the remaining width.
const COL_STATUS: f32 = 90.0;
const COL_DRIFT: f32 = 112.0;
const COL_SLOTS: f32 = 88.0;
const COL_REV: f32 = 136.0;
const COL_USAGE: f32 = 96.0;
/// Fixed action column fitting `RESUME` + `UNDRAIN`.
const ACTIONS_WIDTH: f32 = 128.0;
/// Ledger cell spacing.
const CELL_GAP: f32 = 8.0;
/// Row widths at which the medium and wide column sets fit beside a usable HOST cell.
const MEDIUM_MIN_WIDTH: f32 = 760.0;
const WIDE_MIN_WIDTH: f32 = 960.0;

/// Column set rendered for the available row width.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Tier {
    /// HOST · STATUS · CPU · ACTIONS.
    Narrow,
    /// Adds DRIFT, SLOTS, and RAM.
    Medium,
    /// Adds REV.
    Wide,
}

/// Telemetry channel rendered by a compact usage cell.
#[derive(Clone, Copy)]
enum Usage {
    Cpu,
    Ram,
}

/// Witness-backed `(pause/resume, drain/undrain)` requests for one host row.
type ActionMsgs = (Option<crate::shell::Message>, Option<crate::shell::Message>);

impl crate::shell::CockpitApp {
    /// One host: the dense ledger row plus, when expanded, its detail drawer.
    pub(in crate::views::machines) fn view_ledger_entry<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        auth: &crate::core::CallerAuthContext<'_>,
        unavailable_hosts: &std::collections::BTreeSet<String>,
        now_ms: u64,
    ) -> iced::Element<'a, crate::shell::Message> {
        let actions = Self::ledger_action_msgs(machine, auth, unavailable_hosts);
        let row: iced::Element<'a, crate::shell::Message> = if self.hud.rail_compact {
            let is_expanded = self.hud.expanded_host.as_deref() == Some(machine.name.as_str());
            let top = crate::views::wrap_row(vec![
                Self::ledger_name_toggle(p, machine, is_expanded, iced::Length::Shrink),
                Self::ledger_status_chip(p, machine),
            ])
            .spacing(8.0)
            .line_spacing(4.0)
            .justify_between(true);
            let bottom = crate::views::wrap_row(vec![
                self.ledger_usage_cell(p, machine, Usage::Cpu),
                Self::ledger_pause_drain(p, machine, actions),
            ])
            .spacing(8.0)
            .line_spacing(4.0)
            .justify_between(true);
            iced::widget::container(
                iced::widget::column![top, bottom]
                    .spacing(6)
                    .width(iced::Length::Fill),
            )
            .padding([8, 10])
            .width(iced::Length::Fill)
            .into()
        } else {
            let line = crate::views::width_switch(
                [
                    self.ledger_cells(p, machine, now_ms, actions.clone(), Tier::Narrow),
                    self.ledger_cells(p, machine, now_ms, actions.clone(), Tier::Medium),
                    self.ledger_cells(p, machine, now_ms, actions, Tier::Wide),
                ],
                (MEDIUM_MIN_WIDTH, WIDE_MIN_WIDTH),
            );
            iced::widget::container(line)
                .padding([0, 12])
                .width(iced::Length::Fill)
                .height(iced::Length::Fixed(ROW_HEIGHT))
                .into()
        };
        let pulse_strip: Option<iced::Element<'a, crate::shell::Message>> = self
            .snapshot
            .host_pulse(&machine.name)
            .filter(|hp| {
                hp.ready
                    || hp.active_agents > 0
                    || hp.gpu_util_pct.is_some()
                    || hp.active_vms > 0
                    || hp.cas_http_online
            })
            .map(|hp| {
                iced::widget::container(super::mission::render_host_pulse_strip(p, hp))
                    .padding(iced::Padding {
                        top: 2.0,
                        right: 12.0,
                        bottom: 6.0,
                        left: if self.hud.rail_compact { 10.0 } else { 28.0 },
                    })
                    .width(iced::Length::Fill)
                    .into()
            });

        let mut entry = iced::widget::column![row];
        if let Some(strip) = pulse_strip {
            entry = entry.push(strip);
        }
        if self.hud.expanded_host.as_deref() == Some(machine.name.as_str()) {
            entry = entry.push(self.view_ledger_detail(p, machine, auth));
        }
        entry.into()
    }

    fn ledger_cells<'a>(
        &'a self,
        p: crate::theme::KilnPalette,
        machine: &'a crate::core::MachineRow,
        now_ms: u64,
        actions: ActionMsgs,
        tier: Tier,
    ) -> iced::Element<'a, crate::shell::Message> {
        let is_expanded = self.hud.expanded_host.as_deref() == Some(machine.name.as_str());
        let is_medium = tier >= Tier::Medium;
        let mut line = iced::widget::row![
            Self::ledger_name_toggle(p, machine, is_expanded, iced::Length::Fill),
            cell(Self::ledger_status_chip(p, machine), COL_STATUS),
        ];
        if is_medium {
            line = line
                .push(cell(self.ledger_drift_chip(p, machine, now_ms), COL_DRIFT))
                .push(cell(self.ledger_slots_text(p, machine), COL_SLOTS));
        }
        if tier == Tier::Wide {
            line = line.push(cell(Self::ledger_rev_chip(p, machine), COL_REV));
        }
        line = line.push(cell(self.ledger_usage_cell(p, machine, Usage::Cpu), COL_USAGE));
        if is_medium {
            line = line.push(cell(self.ledger_usage_cell(p, machine, Usage::Ram), COL_USAGE));
        }
        line.push(
            iced::widget::container(Self::ledger_pause_drain(p, machine, actions))
                .width(iced::Length::Fixed(ACTIONS_WIDTH))
                .align_x(iced::alignment::Horizontal::Right),
        )
        .spacing(CELL_GAP)
        .height(iced::Length::Fill)
        .align_y(iced::Alignment::Center)
        .into()
    }
}

/// Fixed-width, vertically centred, clipped ledger cell.
fn cell(
    content: iced::Element<'_, crate::shell::Message>,
    width: f32,
) -> iced::Element<'_, crate::shell::Message> {
    iced::widget::container(content)
        .width(iced::Length::Fixed(width))
        .align_y(iced::alignment::Vertical::Center)
        .clip(true)
        .into()
}
