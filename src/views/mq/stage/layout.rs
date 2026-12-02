//! Lane widths and clickable PR chip hitbox geometry for the speculative train canvas.

pub(crate) const CANVAS_HEIGHT_SINGLE_LANE: f32 = 152.0;
pub(crate) const CANVAS_HEIGHT_BISECT_LANE: f32 = 248.0;
pub(super) const CANVAS_PAD: f32 = 12.0;
pub(super) const LANE1_HEIGHT: f32 = 126.0;
const CHIP_W: f32 = 56.0;
const CHIP_H: f32 = 22.0;
const CHIP_GAP: f32 = 6.0;

#[derive(Clone, Debug)]
pub(crate) struct PrChipHitbox {
    pub(crate) pr_number: u64,
    pub(super) rect: iced::Rectangle,
    pub(super) label: String,
    pub(super) tone: crate::theme::SignalTone,
    pub(super) is_barrier: bool,
}

struct ChipCursor {
    hits: Vec<PrChipHitbox>,
    x: f32,
    y: f32,
    max_x: f32,
}

impl ChipCursor {
    fn new(cap: usize, x: f32, y: f32, max_x: f32) -> Self {
        Self {
            hits: Vec::with_capacity(cap),
            x,
            y,
            max_x,
        }
    }

    fn push(&mut self, pr: u64, tone: crate::theme::SignalTone) {
        if self.x + CHIP_W <= self.max_x {
            self.hits.push(PrChipHitbox {
                pr_number: pr,
                rect: iced::Rectangle::new(
                    iced::Point::new(self.x, self.y),
                    iced::Size::new(CHIP_W, CHIP_H),
                ),
                label: format!("#{pr}"),
                tone,
                is_barrier: false,
            });
            self.x += CHIP_W + CHIP_GAP;
        }
    }
}

pub(super) fn lane1_widths(bounds_width: f32, arrow_w: f32) -> (f32, f32, f32) {
    let inner = (bounds_width - 2.0 * CANVAS_PAD - 2.0 * arrow_w).max(240.0);
    let base_w = (inner * 0.24).clamp(96.0, 195.0);
    let active_w = (inner * 0.37).clamp(110.0, 360.0);
    let preview_w = (inner - base_w - active_w).max(96.0);
    (base_w, active_w, preview_w)
}

pub(super) fn lane2_widths(bounds_width: f32, arrow_w: f32, has_deferred: bool) -> (f32, f32, f32) {
    if has_deferred {
        let inner = (bounds_width - 2.0 * CANVAS_PAD - 2.0 * arrow_w).max(240.0);
        let root_w = (inner * 0.24).clamp(96.0, 210.0);
        let deferred_w = (inner * 0.26).clamp(96.0, 230.0);
        let phase_w = (inner - root_w - deferred_w).max(110.0);
        (root_w, phase_w, deferred_w)
    } else {
        let inner = (bounds_width - 2.0 * CANVAS_PAD - arrow_w).max(240.0);
        let root_w = (inner * 0.26).clamp(96.0, 210.0);
        let phase_w = (inner - root_w).max(140.0);
        (root_w, phase_w, 0.0)
    }
}

pub(super) fn compute_hitboxes(
    mt: &crate::core::MergeTrainStatusView,
    bounds: iced::Size,
) -> Vec<PrChipHitbox> {
    let w = bounds.width;
    let arrow_w = if w < 620.0 { 16.0 } else { 24.0 };
    let (base_w, active_w, preview_w) = lane1_widths(w, arrow_w);
    let active_x = CANVAS_PAD + base_w + arrow_w;
    let preview_x = active_x + active_w + arrow_w;

    let mut hits = collect_active_hitboxes(mt, active_x, active_w);
    if let Some(preview) = &mt.next_batch_preview {
        hits.extend(collect_planned_hitboxes(preview, preview_x, preview_w));
        hits.extend(collect_skipped_hitboxes(preview, preview_x, preview_w));
    }
    if let Some(bisect) = &mt.bisect {
        hits.extend(collect_bisect_hitboxes(bisect, w, arrow_w));
    }
    hits
}

fn collect_active_hitboxes(
    mt: &crate::core::MergeTrainStatusView,
    active_x: f32,
    active_w: f32,
) -> Vec<PrChipHitbox> {
    let active_prs: Vec<u64> = mt.active_batch.as_ref().map_or_else(
        || mt.active_batch_prs.clone(),
        |b| b.entries.iter().map(|e| e.pr_number).collect(),
    );
    let active_tone = if mt.active_batch_is_bisect {
        crate::theme::SignalTone::Warning
    } else {
        crate::theme::SignalTone::Info
    };
    let mut hits = Vec::with_capacity(active_prs.len());
    let mut cx = active_x + 10.0;
    let mut cy = CANVAS_PAD + 34.0;
    for pr in active_prs {
        if cx + CHIP_W > active_x + active_w - 8.0 {
            cx = active_x + 10.0;
            cy += CHIP_H + 5.0;
        }
        if cy + CHIP_H > CANVAS_PAD + LANE1_HEIGHT - 32.0 {
            break;
        }
        hits.push(PrChipHitbox {
            pr_number: pr,
            rect: iced::Rectangle::new(iced::Point::new(cx, cy), iced::Size::new(CHIP_W, CHIP_H)),
            label: format!("#{pr}"),
            tone: active_tone,
            is_barrier: false,
        });
        cx += CHIP_W + CHIP_GAP;
    }
    hits
}

fn collect_planned_hitboxes(
    preview: &crate::core::MergeTrainNextBatchPreviewView,
    preview_x: f32,
    preview_w: f32,
) -> Vec<PrChipHitbox> {
    let mut hits = Vec::with_capacity(preview.planned_prs.len());
    let mut px = preview_x + 10.0;
    let py = CANVAS_PAD + 34.0;
    for &pr in &preview.planned_prs {
        if px + CHIP_W > preview_x + preview_w - 8.0 {
            break;
        }
        let is_barrier = preview.barrier_pr == Some(pr);
        hits.push(PrChipHitbox {
            pr_number: pr,
            rect: iced::Rectangle::new(iced::Point::new(px, py), iced::Size::new(CHIP_W, CHIP_H)),
            label: format!("#{pr}"),
            tone: if is_barrier {
                crate::theme::SignalTone::Danger
            } else {
                crate::theme::SignalTone::Success
            },
            is_barrier,
        });
        px += CHIP_W + CHIP_GAP;
    }
    hits
}

fn collect_skipped_hitboxes(
    preview: &crate::core::MergeTrainNextBatchPreviewView,
    preview_x: f32,
    preview_w: f32,
) -> Vec<PrChipHitbox> {
    let mut hits = Vec::with_capacity(preview.skipped_prs.len());
    let mut sx = preview_x + 10.0;
    let sy = CANVAS_PAD + 66.0;
    for skipped in &preview.skipped_prs {
        let sw = if skipped.is_barrier { 88.0 } else { 62.0 };
        if sx + sw > preview_x + preview_w - 8.0 {
            break;
        }
        let label = if skipped.is_barrier {
            format!("#{} BARR", skipped.pr_number)
        } else {
            format!("#{} SKIP", skipped.pr_number)
        };
        let tone = if skipped.is_barrier {
            crate::theme::SignalTone::Danger
        } else {
            crate::theme::SignalTone::Warning
        };
        hits.push(PrChipHitbox {
            pr_number: skipped.pr_number,
            rect: iced::Rectangle::new(iced::Point::new(sx, sy), iced::Size::new(sw, 20.0)),
            label,
            tone,
            is_barrier: skipped.is_barrier,
        });
        sx += sw + CHIP_GAP;
    }
    hits
}

fn collect_bisect_hitboxes(
    bisect: &crate::core::MergeTrainBisectView,
    bounds_w: f32,
    arrow_w: f32,
) -> Vec<PrChipHitbox> {
    let lane2_y = CANVAS_PAD + LANE1_HEIGHT + 12.0;
    let (root_w, phase_w, deferred_w) =
        lane2_widths(bounds_w, arrow_w, !bisect.deferred.is_empty());
    let phase_x = CANVAS_PAD + root_w + arrow_w;
    let by = lane2_y + 36.0;
    let max_x = phase_x + phase_w - 8.0;

    let mut hits = collect_phase_hitboxes(&bisect.phase, phase_x + 10.0, (by, max_x));
    if deferred_w > 0.0 {
        let def_x = phase_x + phase_w + arrow_w;
        let mut cursor = ChipCursor::new(
            bisect.deferred.len(),
            def_x + 10.0,
            by,
            def_x + deferred_w - 8.0,
        );
        for e in &bisect.deferred {
            cursor.push(e.pr_number, crate::theme::SignalTone::Queued);
        }
        hits.extend(cursor.hits);
    }
    hits
}

fn collect_phase_hitboxes(
    phase: &crate::core::MergeTrainBisectPhaseView,
    start_x: f32,
    bounds: (f32, f32),
) -> Vec<PrChipHitbox> {
    let (by, max_x) = bounds;
    let cap = match phase {
        crate::core::MergeTrainBisectPhaseView::ProbingLeft { left, right } => {
            left.len() + right.len()
        }
        crate::core::MergeTrainBisectPhaseView::ProbingRight { right } => right.len(),
        crate::core::MergeTrainBisectPhaseView::PairProbeFirst { .. }
        | crate::core::MergeTrainBisectPhaseView::PairProbeSecond { .. } => 2,
        crate::core::MergeTrainBisectPhaseView::Unknown { .. } => 0,
    };
    let mut row = ChipCursor::new(cap, start_x, by, max_x);
    match phase {
        crate::core::MergeTrainBisectPhaseView::ProbingLeft { left, right } => {
            for e in left {
                row.push(e.pr_number, crate::theme::SignalTone::Warning);
            }
            row.x += 10.0;
            for e in right {
                row.push(e.pr_number, crate::theme::SignalTone::Queued);
            }
        }
        crate::core::MergeTrainBisectPhaseView::ProbingRight { right } => {
            for e in right {
                row.push(e.pr_number, crate::theme::SignalTone::Warning);
            }
        }
        crate::core::MergeTrainBisectPhaseView::PairProbeFirst { first, second } => {
            row.push(first.pr_number, crate::theme::SignalTone::Warning);
            row.x += 10.0;
            row.push(second.pr_number, crate::theme::SignalTone::Queued);
        }
        crate::core::MergeTrainBisectPhaseView::PairProbeSecond { first, second, .. } => {
            row.push(first.pr_number, crate::theme::SignalTone::Success);
            row.x += 12.0;
            row.push(second.pr_number, crate::theme::SignalTone::Warning);
        }
        crate::core::MergeTrainBisectPhaseView::Unknown { .. } => {}
    }
    row.hits
}
