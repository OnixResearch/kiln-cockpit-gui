//! 60s CPU/RAM sparkline drawn as hairline-tracked bars in NASA-1975 semantic tones.

const WARNING_PCT: f32 = 75.0;
const DANGER_PCT: f32 = 90.0;
const BAR_GAP_PX: f32 = 1.0;

struct Sparkline {
    values: Vec<f32>,
    current_pct: f32,
    palette: crate::theme::KilnPalette,
}

fn tone_for(p: crate::theme::KilnPalette, pct: f32) -> iced::Color {
    if pct >= DANGER_PCT {
        p.danger
    } else if pct >= WARNING_PCT {
        p.warning
    } else {
        p.foreground
    }
}

impl<M> crate::views::ClippedCanvasProgram<M> for Sparkline {
    type State = ();

    fn draw_frame(
        &self,
        _state: &Self::State,
        frame: &mut iced::widget::canvas::Frame,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) {
        let p = self.palette;
        frame.fill_rectangle(bounds.position(), bounds.size(), p.muted);
        frame.stroke(
            &iced::widget::canvas::Path::rectangle(bounds.position(), bounds.size()),
            crate::theme::solid_stroke(p.border, 1.0),
        );
        let capacity = crate::core::upgrade::MAX_SPARK_SAMPLES.max(1);
        let slots = u16::try_from(capacity).map_or(1.0, f32::from);
        let inner_h = (bounds.height - 2.0).max(1.0);
        let slot_w = ((bounds.width - 2.0) / slots).max(1.0);
        let bar_w = (slot_w - BAR_GAP_PX).max(1.0);
        let skip = self.values.len().saturating_sub(capacity);
        let lead = capacity.saturating_sub(self.values.len());
        let last_idx = self.values.len().saturating_sub(1);
        for (idx, value) in self.values.iter().enumerate().skip(skip) {
            let pct = value.clamp(0.0, 100.0);
            let slot = u16::try_from(lead.saturating_add(idx - skip)).map_or(0.0, f32::from);
            let height = (inner_h * pct / 100.0).max(1.0);
            let x = bounds.x + 1.0 + slot * slot_w;
            let y = bounds.y + 1.0 + inner_h - height;
            let mut color = tone_for(p, pct);
            if idx != last_idx {
                color.a = 0.55;
            }
            frame.fill_rectangle(
                iced::Point::new(x, y),
                iced::Size::new(bar_w, height),
                color,
            );
        }
        if self.values.is_empty() {
            let height = (inner_h * self.current_pct / 100.0).max(1.0);
            frame.fill_rectangle(
                iced::Point::new(
                    bounds.x + bounds.width - 1.0 - bar_w,
                    bounds.y + 1.0 + inner_h - height,
                ),
                iced::Size::new(bar_w, height),
                tone_for(p, self.current_pct),
            );
        }
    }
}

/// Fixed-size sparkline of 0–100 `values` (oldest first); bars at or above 75% turn
/// amber and at or above 90% crimson, with the newest sample drawn at full ink.
pub fn render_sparkline<'a>(
    p: crate::theme::KilnPalette,
    values: Vec<f32>,
    current_pct: f32,
    width: f32,
    height: f32,
) -> iced::Element<'a, crate::shell::Message> {
    crate::views::clipped_canvas(Sparkline {
        values,
        current_pct: current_pct.clamp(0.0, 100.0),
        palette: p,
    })
    .width(iced::Length::Fixed(width))
    .height(iced::Length::Fixed(height))
    .into()
}
