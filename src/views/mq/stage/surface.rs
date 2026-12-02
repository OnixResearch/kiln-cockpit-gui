//! Interactive `ClippedCanvasProgram` implementation for the speculative merge-train strip.

#[derive(Clone, Debug, Default)]
pub(crate) struct MergeTrainCanvasState {
    hovered_pr: Option<u64>,
}

/// Interactive NASA-1975 0px canvas rendering `dev @ base_sha -> ACTIVE BATCH -> NEXT BATCH PREVIEW`
/// and a dynamic second lane whenever binary-split or pair-probe bisection is active.
pub(crate) struct MergeTrainStripCanvas<'a> {
    pub(crate) mt: &'a crate::core::MergeTrainStatusView,
    pub(crate) selected_pr: Option<u64>,
    pub(crate) overlapping_with_selected: std::collections::BTreeSet<u64>,
    pub(crate) palette: crate::theme::KilnPalette,
}

impl MergeTrainStripCanvas<'_> {
    pub(crate) fn compute_hitboxes(&self, bounds: iced::Size) -> Vec<super::layout::PrChipHitbox> {
        super::layout::compute_hitboxes(self.mt, bounds)
    }
}

impl crate::views::ClippedCanvasProgram<crate::shell::Message> for MergeTrainStripCanvas<'_> {
    type State = MergeTrainCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: iced::widget::canvas::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> (
        iced::widget::canvas::event::Status,
        Option<crate::shell::Message>,
    ) {
        let hits = self.compute_hitboxes(bounds.size());
        match event {
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                let hovered = cursor.position_in(bounds).and_then(|pos| {
                    hits.iter()
                        .find(|h| h.rect.contains(pos))
                        .map(|h| h.pr_number)
                });
                state.hovered_pr = hovered;
                (iced::widget::canvas::event::Status::Ignored, None)
            }
            iced::widget::canvas::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Left,
            )) => {
                if let Some(pos) = cursor.position_in(bounds)
                    && let Some(hit) = hits.iter().find(|h| h.rect.contains(pos))
                {
                    return (
                        iced::widget::canvas::event::Status::Captured,
                        Some(crate::shell::Message::SelectMergeQueuePr(Some(
                            hit.pr_number,
                        ))),
                    );
                }
                (iced::widget::canvas::event::Status::Ignored, None)
            }
            _ => (iced::widget::canvas::event::Status::Ignored, None),
        }
    }

    fn draw_frame(
        &self,
        state: &Self::State,
        frame: &mut iced::widget::canvas::Frame,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) {
        let p = self.palette;
        let w = bounds.width;
        let canvas_bg = if p.dark {
            crate::theme::hex(0x0C0D10)
        } else {
            p.muted
        };
        let style = super::primary::BoxStyle {
            palette: p,
            box_bg: if p.dark {
                crate::theme::hex(0x16181D)
            } else {
                p.secondary
            },
            box_muted_fg: if p.dark {
                crate::theme::hex(0xB8BEC9)
            } else {
                p.muted_foreground
            },
        };
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), canvas_bg);

        let lane1_mid_y = super::layout::CANVAS_PAD + super::layout::LANE1_HEIGHT * 0.5;
        let arrow_w = if w < 620.0 { 16.0 } else { 24.0 };
        let (base_w, active_w, preview_w) = super::layout::lane1_widths(w, arrow_w);
        let active_x = super::layout::CANVAS_PAD + base_w + arrow_w;
        let preview_x = active_x + active_w + arrow_w;

        super::primary::draw_base_box(frame, self.mt, &style, base_w);
        super::shapes::draw_arrow(
            frame,
            super::layout::CANVAS_PAD + base_w + 3.0,
            active_x - 3.0,
            lane1_mid_y,
            p.frame,
        );
        super::primary::draw_active_box(frame, self.mt, &style, active_x, active_w);
        super::shapes::draw_arrow(
            frame,
            active_x + active_w + 3.0,
            preview_x - 3.0,
            lane1_mid_y,
            p.frame,
        );
        super::primary::draw_preview_box(frame, self.mt, &style, preview_x, preview_w);

        if let Some(bisect) = &self.mt.bisect {
            super::secondary::draw_bisect_lane(frame, bisect, &style, w, arrow_w);
        }

        let hits = self.compute_hitboxes(bounds.size());
        super::secondary::draw_pr_chips(
            frame,
            &hits,
            p,
            (self.selected_pr, state.hovered_pr),
            &self.overlapping_with_selected,
        );
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if cursor.is_over(bounds) && state.hovered_pr.is_some() {
            iced::mouse::Interaction::Pointer
        } else {
            iced::mouse::Interaction::None
        }
    }
}
