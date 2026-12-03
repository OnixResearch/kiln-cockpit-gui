//! Compact 60s CPU/RAM sparkline plus gauge-smoothed percentage for one ledger row.

/// Sparkline footprint inside a ledger usage cell.
const SPARK_WIDTH: f32 = 60.0;
const SPARK_HEIGHT: f32 = 16.0;

impl crate::shell::CockpitApp {
    /// 60s sparkline and eased `NN%` readout, or a muted `NO SAMPLE` placeholder.
    pub(super) fn ledger_usage_cell<'a>(
        &self,
        p: crate::theme::KilnPalette,
        machine: &crate::core::MachineRow,
        usage: super::Usage,
    ) -> iced::Element<'a, crate::shell::Message> {
        let (sample, metric, series) = match usage {
            super::Usage::Cpu => (
                machine.cpu_pct,
                "cpu",
                self.hud.telemetry.cpu_series(&machine.name),
            ),
            super::Usage::Ram => (
                machine.mem_pct,
                "mem",
                self.hud.telemetry.mem_series(&machine.name),
            ),
        };
        let Some(raw) = sample else {
            return iced::widget::text("NO SAMPLE")
                .font(crate::views::FONT_MONO)
                .size(9)
                .color(p.muted_foreground)
                .wrapping(iced::widget::text::Wrapping::None)
                .into();
        };
        let smooth = self.gauges.display(&machine.name, metric, raw).clamp(0.0, 100.0);
        let pct_color = if smooth >= 90.0 {
            p.danger
        } else if smooth >= 75.0 {
            p.warning
        } else {
            p.foreground
        };
        iced::widget::row![
            crate::views::chrome::render_sparkline(p, series, smooth, SPARK_WIDTH, SPARK_HEIGHT),
            iced::widget::text(format!("{smooth:>3.0}%"))
                .font(crate::views::FONT_MONO_BOLD)
                .size(10)
                .color(pct_color)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .into()
    }
}
