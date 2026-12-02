//! Dedicated Merge Queue (Speculative Merge Train) cockpit view.
//!
//! Renders the live speculative batch pipeline (`MergeTrainStripCanvas`),
//! 6-KPI telemetry strip (covering all 12 counters), unified in-flight + queued
//! PR table (preventing false empty states while batches run), touched-path
//! overlap & mechanical-allowlist inspector, Tier-3 unwind-warning eject panel,
//! and bounded live events/hooks audit feed in NASA-1975 0px square geometry.

use std::collections::BTreeSet;

use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, Event as CanvasEvent, Frame, Path, Stroke, Text};
use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, progress_bar, row, text,
    text_input, vertical_rule,
};
use iced::{Alignment, Color, Element, Length, Pixels, Point, Rectangle, Size, mouse};

use crate::core::{
    ApiTokenAction, DEFAULT_MERGE_TRAIN_BATCH_WAIT_MS, DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
    DEFAULT_MERGE_TRAIN_MAX_CONFLICT_ITERS, DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS,
    MERGE_TRAIN_GREEN_WARN_MS, MergeQueueFilter, MergeQueueRowKind, MergeQueueUnifiedRow,
    MergeTrainBisectPhaseView, MergeTrainEventView, MergeTrainStatusView, PendingMutation,
    abbreviate_id, classify_pr_touched_paths, compute_green_freshness, format_compact_duration_ms,
    format_utc_hms_ms, merge_train_entry_matches_filter, merge_train_in_flight_count,
    project_merge_queue_rows, prove_merge_train_flush, prove_merge_train_pause,
    prove_merge_train_reorder, prove_merge_train_resume,
};
use crate::theme::{self, KilnPalette, SignalTone};
use crate::views::{
    AdaptiveSplitRatio, ClippedCanvasProgram, FONT_MONO, FONT_MONO_BOLD, FONT_SANS, adaptive_split,
    clipped_canvas, panel_header, signal_badge, wrap_row,
};
use crate::{CockpitApp, Message};

const CANVAS_HEIGHT_SINGLE_LANE: f32 = 152.0;
const CANVAS_HEIGHT_BISECT_LANE: f32 = 248.0;
const CANVAS_PAD: f32 = 12.0;

fn lane1_widths(bounds_width: f32, arrow_w: f32) -> (f32, f32, f32) {
    let inner = (bounds_width - 2.0 * CANVAS_PAD - 2.0 * arrow_w).max(240.0);
    let base_w = (inner * 0.24).clamp(96.0, 195.0);
    let active_w = (inner * 0.37).clamp(110.0, 360.0);
    let preview_w = (inner - base_w - active_w).max(96.0);
    (base_w, active_w, preview_w)
}

fn lane2_widths(bounds_width: f32, arrow_w: f32, has_deferred: bool) -> (f32, f32, f32) {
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

#[derive(Clone, Debug)]
struct CanvasPrHitbox {
    pr_number: u64,
    rect: Rectangle,
    label: String,
    tone: SignalTone,
    is_barrier: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MergeTrainCanvasState {
    hovered_pr: Option<u64>,
}

/// Interactive NASA-1975 0px canvas rendering `dev @ base_sha -> ACTIVE BATCH -> NEXT BATCH PREVIEW`
/// and a dynamic second lane whenever binary-split or pair-probe bisection is active.
struct MergeTrainStripCanvas<'a> {
    mt: &'a MergeTrainStatusView,
    selected_pr: Option<u64>,
    overlapping_with_selected: BTreeSet<u64>,
    palette: KilnPalette,
}

impl MergeTrainStripCanvas<'_> {
    fn compute_hitboxes(&self, bounds: Size) -> Vec<CanvasPrHitbox> {
        let mut hits = Vec::new();
        let w = bounds.width;
        let lane1_y = CANVAS_PAD;
        let lane1_h = 126.0;
        let arrow_w = if w < 620.0 { 16.0 } else { 24.0 };
        let (base_w, active_w, preview_w) = lane1_widths(w, arrow_w);
        let preview_x = CANVAS_PAD + base_w + arrow_w + active_w + arrow_w;

        // Active batch PR chips
        let active_x = CANVAS_PAD + base_w + arrow_w;
        let active_prs: Vec<u64> = self.mt.active_batch.as_ref().map_or_else(
            || self.mt.active_batch_prs.clone(),
            |b| b.entries.iter().map(|e| e.pr_number).collect(),
        );
        let active_tone = if self.mt.active_batch_is_bisect {
            SignalTone::Warning
        } else {
            SignalTone::Info
        };
        let chip_w = 56.0;
        let chip_h = 22.0;
        let chip_gap = 6.0;
        let mut cx = active_x + 10.0;
        let mut cy = lane1_y + 34.0;
        for pr in active_prs {
            if cx + chip_w > active_x + active_w - 8.0 {
                cx = active_x + 10.0;
                cy += chip_h + 5.0;
            }
            if cy + chip_h > lane1_y + lane1_h - 32.0 {
                break;
            }
            hits.push(CanvasPrHitbox {
                pr_number: pr,
                rect: Rectangle::new(Point::new(cx, cy), Size::new(chip_w, chip_h)),
                label: format!("#{pr}"),
                tone: active_tone,
                is_barrier: false,
            });
            cx += chip_w + chip_gap;
        }

        // Next batch preview planned PR chips
        if let Some(preview) = &self.mt.next_batch_preview {
            let mut px = preview_x + 10.0;
            let py = lane1_y + 34.0;
            for &pr in &preview.planned_prs {
                if px + chip_w > preview_x + preview_w - 8.0 {
                    break;
                }
                let is_barrier = preview.barrier_pr == Some(pr);
                hits.push(CanvasPrHitbox {
                    pr_number: pr,
                    rect: Rectangle::new(Point::new(px, py), Size::new(chip_w, chip_h)),
                    label: format!("#{pr}"),
                    tone: if is_barrier {
                        SignalTone::Danger
                    } else {
                        SignalTone::Success
                    },
                    is_barrier,
                });
                px += chip_w + chip_gap;
            }
            // Skipped PR chips on the second row of preview box
            let mut sx = preview_x + 10.0;
            let sy = lane1_y + 66.0;
            for skipped in &preview.skipped_prs {
                let sw = if skipped.is_barrier { 88.0 } else { 62.0 };
                if sx + sw > preview_x + preview_w - 8.0 {
                    break;
                }
                hits.push(CanvasPrHitbox {
                    pr_number: skipped.pr_number,
                    rect: Rectangle::new(Point::new(sx, sy), Size::new(sw, 20.0)),
                    label: if skipped.is_barrier {
                        format!("#{} BARR", skipped.pr_number)
                    } else {
                        format!("#{} SKIP", skipped.pr_number)
                    },
                    tone: if skipped.is_barrier {
                        SignalTone::Danger
                    } else {
                        SignalTone::Warning
                    },
                    is_barrier: skipped.is_barrier,
                });
                sx += sw + 6.0;
            }
        }

        // Lane 2: Bisect tree PR chips when bisect is active
        if let Some(bisect) = &self.mt.bisect {
            let lane2_y = lane1_y + lane1_h + 12.0;
            let (root_w, phase_w, deferred_w) =
                lane2_widths(w, arrow_w, !bisect.deferred.is_empty());
            let phase_x = CANVAS_PAD + root_w + arrow_w;

            let mut bx = phase_x + 10.0;
            let by = lane2_y + 36.0;
            let add_bisect_chip =
                |hits: &mut Vec<CanvasPrHitbox>, x: &mut f32, pr: u64, tone: SignalTone| {
                    if *x + chip_w <= phase_x + phase_w - 8.0 {
                        hits.push(CanvasPrHitbox {
                            pr_number: pr,
                            rect: Rectangle::new(Point::new(*x, by), Size::new(chip_w, 22.0)),
                            label: format!("#{pr}"),
                            tone,
                            is_barrier: false,
                        });
                        *x += chip_w + 6.0;
                    }
                };

            match &bisect.phase {
                MergeTrainBisectPhaseView::ProbingLeft { left, right } => {
                    for e in left {
                        add_bisect_chip(&mut hits, &mut bx, e.pr_number, SignalTone::Warning);
                    }
                    bx += 10.0;
                    for e in right {
                        add_bisect_chip(&mut hits, &mut bx, e.pr_number, SignalTone::Queued);
                    }
                }
                MergeTrainBisectPhaseView::ProbingRight { right } => {
                    for e in right {
                        add_bisect_chip(&mut hits, &mut bx, e.pr_number, SignalTone::Warning);
                    }
                }
                MergeTrainBisectPhaseView::PairProbeFirst { first, second } => {
                    add_bisect_chip(&mut hits, &mut bx, first.pr_number, SignalTone::Warning);
                    bx += 10.0;
                    add_bisect_chip(&mut hits, &mut bx, second.pr_number, SignalTone::Queued);
                }
                MergeTrainBisectPhaseView::PairProbeSecond { first, second, .. } => {
                    add_bisect_chip(&mut hits, &mut bx, first.pr_number, SignalTone::Success);
                    bx += 12.0;
                    add_bisect_chip(&mut hits, &mut bx, second.pr_number, SignalTone::Warning);
                }
                MergeTrainBisectPhaseView::Unknown { .. } => {}
            }

            if deferred_w > 0.0 {
                let def_x = phase_x + phase_w + arrow_w;
                let mut dx = def_x + 10.0;
                for e in &bisect.deferred {
                    if dx + chip_w > def_x + deferred_w - 8.0 {
                        break;
                    }
                    hits.push(CanvasPrHitbox {
                        pr_number: e.pr_number,
                        rect: Rectangle::new(Point::new(dx, by), Size::new(chip_w, 22.0)),
                        label: format!("#{pr}", pr = e.pr_number),
                        tone: SignalTone::Queued,
                        is_barrier: false,
                    });
                    dx += chip_w + 6.0;
                }
            }
        }

        hits
    }
}

impl ClippedCanvasProgram<Message> for MergeTrainStripCanvas<'_> {
    type State = MergeTrainCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: CanvasEvent,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let hits = self.compute_hitboxes(bounds.size());
        match event {
            CanvasEvent::Mouse(mouse::Event::CursorMoved { .. }) => {
                let hovered = cursor.position_in(bounds).and_then(|pos| {
                    hits.iter()
                        .find(|h| h.rect.contains(pos))
                        .map(|h| h.pr_number)
                });
                state.hovered_pr = hovered;
                (canvas::event::Status::Ignored, None)
            }
            CanvasEvent::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds)
                    && let Some(hit) = hits.iter().find(|h| h.rect.contains(pos))
                {
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::SelectMergeQueuePr(Some(hit.pr_number))),
                    );
                }
                (canvas::event::Status::Ignored, None)
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }

    fn draw_frame(
        &self,
        state: &Self::State,
        frame: &mut Frame,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) {
        let p = self.palette;
        let w = bounds.width;

        // Background canvas surface (0px sharp frame) & elevated card surface
        let canvas_bg = if p.dark {
            theme::hex(0x0C0D10)
        } else {
            p.muted
        };
        let box_bg = if p.dark {
            theme::hex(0x16181D)
        } else {
            p.secondary
        };
        let box_muted_fg = if p.dark {
            theme::hex(0xB8BEC9)
        } else {
            p.muted_foreground
        };
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), canvas_bg);

        let lane1_y = CANVAS_PAD;
        let lane1_h = 126.0;
        let arrow_w = if w < 620.0 { 16.0 } else { 24.0 };
        let (base_w, active_w, preview_w) = lane1_widths(w, arrow_w);
        let active_x = CANVAS_PAD + base_w + arrow_w;
        let preview_x = active_x + active_w + arrow_w;

        // --- Box 1: Target base ---
        draw_panel_box(
            frame,
            Point::new(CANVAS_PAD, lane1_y),
            Size::new(base_w, lane1_h),
            box_bg,
            p.frame,
        );
        draw_header_strip(
            frame,
            Point::new(CANVAS_PAD, lane1_y),
            base_w,
            "TARGET BASE",
            p,
            None,
        );
        let base_sha = self
            .mt
            .target_base_sha
            .as_deref()
            .map_or_else(|| "pending".to_owned(), |s| abbreviate_id(s, 8));
        draw_mono_text(
            frame,
            &format!("{} @ {base_sha}", self.mt.target_branch),
            Point::new(CANVAS_PAD + 10.0, lane1_y + 44.0),
            12.0,
            p.foreground,
            true,
        );
        let state_note = if self.mt.paused {
            "TRAIN PAUSED"
        } else if self.mt.bisect.is_some() {
            "BISECTING CULPRIT"
        } else if self.mt.active_batch_id.is_some() {
            "SPECULATIVE CI LIVE"
        } else {
            "IDLE · READY"
        };
        let state_color = if self.mt.paused || self.mt.bisect.is_some() {
            p.warning
        } else if self.mt.active_batch_id.is_some() {
            p.info
        } else {
            p.success
        };
        draw_mono_text(
            frame,
            state_note,
            Point::new(CANVAS_PAD + 10.0, lane1_y + 68.0),
            10.0,
            state_color,
            true,
        );
        draw_mono_text(
            frame,
            "CAS FAST-FORWARD",
            Point::new(CANVAS_PAD + 10.0, lane1_y + 92.0),
            9.5,
            box_muted_fg,
            false,
        );

        // Arrow 1 -> 2
        draw_arrow(
            frame,
            CANVAS_PAD + base_w + 3.0,
            active_x - 3.0,
            lane1_y + lane1_h * 0.5,
            p.frame,
        );

        // --- Box 2: Active Batch ---
        let active_border = if self.mt.active_batch_is_bisect {
            p.warning
        } else if self.mt.active_batch_id.is_some() {
            p.info
        } else {
            p.border_emphasis
        };
        draw_panel_box(
            frame,
            Point::new(active_x, lane1_y),
            Size::new(active_w, lane1_h),
            box_bg,
            active_border,
        );
        let active_title = match &self.mt.active_batch_id {
            Some(bid) if self.mt.active_batch_is_bisect => {
                format!("ACTIVE BISECT · {}", abbreviate_id(bid, 12))
            }
            Some(bid) => format!("ACTIVE BATCH · {}", abbreviate_id(bid, 12)),
            None => "ACTIVE BATCH · IDLE".to_owned(),
        };
        draw_header_strip(
            frame,
            Point::new(active_x, lane1_y),
            active_w,
            &active_title,
            p,
            self.mt.active_batch_id.as_ref().map(|_| active_border),
        );

        let max_iters = self
            .mt
            .policy
            .as_ref()
            .map(|pol| pol.max_conflict_iterations)
            .filter(|&n| n > 0)
            .unwrap_or(DEFAULT_MERGE_TRAIN_MAX_CONFLICT_ITERS);
        let iters = self
            .mt
            .active_batch
            .as_ref()
            .map_or(0, |b| b.conflict_iterations);
        if self.mt.active_batch_id.is_none() {
            draw_mono_text(
                frame,
                "No batch in flight.",
                Point::new(active_x + 10.0, lane1_y + 48.0),
                11.0,
                box_muted_fg,
                false,
            );
        }
        // Mechanical regeneration meter at bottom of Active Batch box
        let meter_y = lane1_y + lane1_h - 24.0;
        draw_mono_text(
            frame,
            &format!("MECH REGEN {iters}/{max_iters}"),
            Point::new(active_x + 10.0, meter_y + 5.0),
            9.5,
            if iters >= max_iters {
                p.danger
            } else if iters > 0 {
                p.warning
            } else {
                box_muted_fg
            },
            true,
        );
        let bar_x = active_x + 112.0;
        let bar_w = (active_w - 122.0).max(40.0);
        frame.fill_rectangle(Point::new(bar_x, meter_y), Size::new(bar_w, 10.0), p.muted);
        let fill_ratio = if max_iters == 0 {
            0.0
        } else {
            (f32::from(u16::try_from(iters).unwrap_or(u16::MAX))
                / f32::from(u16::try_from(max_iters).unwrap_or(1)))
            .clamp(0.0, 1.0)
        };
        if fill_ratio > 0.0 {
            let fill_color = if iters >= max_iters {
                p.danger
            } else {
                p.warning
            };
            frame.fill_rectangle(
                Point::new(bar_x, meter_y),
                Size::new(bar_w * fill_ratio, 10.0),
                fill_color,
            );
        }
        frame.stroke(
            &Path::rectangle(Point::new(bar_x, meter_y), Size::new(bar_w, 10.0)),
            Stroke::default()
                .with_color(p.border_emphasis)
                .with_width(1.0),
        );

        // Arrow 2 -> 3
        draw_arrow(
            frame,
            active_x + active_w + 3.0,
            preview_x - 3.0,
            lane1_y + lane1_h * 0.5,
            p.frame,
        );

        // --- Box 3: Next Batch Preview ---
        let has_barrier = self
            .mt
            .next_batch_preview
            .as_ref()
            .is_some_and(|pv| pv.barrier_pr.is_some());
        let preview_border = if has_barrier {
            p.danger
        } else {
            p.border_emphasis
        };
        draw_panel_box(
            frame,
            Point::new(preview_x, lane1_y),
            Size::new(preview_w, lane1_h),
            box_bg,
            preview_border,
        );
        let preview_header = match &self.mt.next_batch_preview {
            Some(pv) if pv.flush_ready => "NEXT BATCH PREVIEW · FLUSH READY".to_owned(),
            Some(pv) => format!(
                "NEXT BATCH PREVIEW · AUTO-FLUSH {}",
                format_compact_duration_ms(pv.wait_remaining_ms)
            ),
            None => "NEXT BATCH PREVIEW · EMPTY".to_owned(),
        };
        draw_header_strip(
            frame,
            Point::new(preview_x, lane1_y),
            preview_w,
            &preview_header,
            p,
            has_barrier.then_some(p.danger),
        );
        if let Some(preview) = &self.mt.next_batch_preview {
            if let Some(first_skip) = preview.skipped_prs.first() {
                let overlap_pr = first_skip
                    .overlapping_prs
                    .first()
                    .map_or_else(String::new, |n| format!(" vs #{n}"));
                let overlap_path = first_skip
                    .overlapping_paths
                    .first()
                    .map_or_else(String::new, |path| format!(" ({})", clip_middle(path, 28)));
                let reason_line = if first_skip.is_barrier {
                    format!(
                        "BARRIER #{} ({} skips): blocks later jumps",
                        first_skip.pr_number, first_skip.fifo_skips
                    )
                } else {
                    format!(
                        "skipped #{}{overlap_pr}{overlap_path}",
                        first_skip.pr_number
                    )
                };
                draw_mono_text(
                    frame,
                    &reason_line,
                    Point::new(preview_x + 10.0, lane1_y + 98.0),
                    9.5,
                    if first_skip.is_barrier {
                        p.danger
                    } else {
                        p.warning
                    },
                    first_skip.is_barrier,
                );
            } else if !preview.planned_prs.is_empty() {
                draw_mono_text(
                    frame,
                    "All planned PRs are path-disjoint (or mechanical-only).",
                    Point::new(preview_x + 10.0, lane1_y + 98.0),
                    9.5,
                    box_muted_fg,
                    false,
                );
            }
        } else {
            draw_mono_text(
                frame,
                "Queue has no pending PRs for next batch.",
                Point::new(preview_x + 10.0, lane1_y + 52.0),
                10.5,
                box_muted_fg,
                false,
            );
        }

        // --- Lane 2: Bisect Tree (dynamically opened when bisect.is_some()) ---
        if let Some(bisect) = &self.mt.bisect {
            let lane2_y = lane1_y + lane1_h + 12.0;
            let lane2_h = 86.0;
            let (root_w, phase_w, deferred_w) =
                lane2_widths(w, arrow_w, !bisect.deferred.is_empty());
            let phase_x = CANVAS_PAD + root_w + arrow_w;

            draw_panel_box(
                frame,
                Point::new(CANVAS_PAD, lane2_y),
                Size::new(root_w, lane2_h),
                box_bg,
                p.warning,
            );
            draw_header_strip(
                frame,
                Point::new(CANVAS_PAD, lane2_y),
                root_w,
                "BISECT ROOT",
                p,
                Some(p.warning),
            );
            draw_mono_text(
                frame,
                &abbreviate_id(&bisect.root_batch_id, 14),
                Point::new(CANVAS_PAD + 10.0, lane2_y + 42.0),
                11.0,
                p.foreground,
                true,
            );
            draw_mono_text(
                frame,
                &format!("base {}", abbreviate_id(&bisect.base_sha, 8)),
                Point::new(CANVAS_PAD + 10.0, lane2_y + 62.0),
                9.5,
                box_muted_fg,
                false,
            );

            draw_arrow(
                frame,
                CANVAS_PAD + root_w + 3.0,
                phase_x - 3.0,
                lane2_y + lane2_h * 0.5,
                p.warning,
            );

            draw_panel_box(
                frame,
                Point::new(phase_x, lane2_y),
                Size::new(phase_w, lane2_h),
                box_bg,
                p.warning,
            );
            let phase_header = match &bisect.phase {
                MergeTrainBisectPhaseView::ProbingLeft { left, right } => format!(
                    "BISECT · PROBING LEFT ({}) | RIGHT HELD ({})",
                    left.len(),
                    right.len()
                ),
                MergeTrainBisectPhaseView::ProbingRight { right } => {
                    format!("BISECT · PROBING RIGHT ({})", right.len())
                }
                MergeTrainBisectPhaseView::PairProbeFirst { .. } => {
                    "PAIR PROBE 1/2 · TESTING FIRST SOLO".to_owned()
                }
                MergeTrainBisectPhaseView::PairProbeSecond {
                    first_landed_sha, ..
                } => format!(
                    "PAIR PROBE 2/2 · 1ST PASS ({}) HELD PENDING 2ND",
                    abbreviate_id(first_landed_sha, 6)
                ),
                MergeTrainBisectPhaseView::Unknown { label } => {
                    format!("BISECT · {}", label.to_uppercase())
                }
            };
            draw_header_strip(
                frame,
                Point::new(phase_x, lane2_y),
                phase_w,
                &phase_header,
                p,
                Some(p.warning),
            );
            let phase_footer = match &bisect.phase {
                MergeTrainBisectPhaseView::PairProbeSecond {
                    first,
                    first_landed_sha,
                    second,
                    ..
                } => format!(
                    "#{} passed -> {} (held); testing #{} to detect interacting pair",
                    first.pr_number,
                    abbreviate_id(first_landed_sha, 8),
                    second.pr_number
                ),
                MergeTrainBisectPhaseView::PairProbeFirst { first, second } => format!(
                    "Testing #{} solo on base; #{} held pending verdict",
                    first.pr_number, second.pr_number
                ),
                MergeTrainBisectPhaseView::ProbingLeft { .. } => {
                    "Binary split: probing left half first; right half waits".to_owned()
                }
                MergeTrainBisectPhaseView::ProbingRight { .. } => {
                    "Left half landed cleanly; isolating culprit in right half".to_owned()
                }
                MergeTrainBisectPhaseView::Unknown { .. } => "Active culprit isolation".to_owned(),
            };
            draw_mono_text(
                frame,
                &phase_footer,
                Point::new(phase_x + 10.0, lane2_y + 68.0),
                9.5,
                box_muted_fg,
                false,
            );

            if deferred_w > 0.0 {
                let def_x = phase_x + phase_w + arrow_w;
                draw_arrow(
                    frame,
                    phase_x + phase_w + 3.0,
                    def_x - 3.0,
                    lane2_y + lane2_h * 0.5,
                    p.border_emphasis,
                );
                draw_panel_box(
                    frame,
                    Point::new(def_x, lane2_y),
                    Size::new(deferred_w, lane2_h),
                    box_bg,
                    p.border_emphasis,
                );
                draw_header_strip(
                    frame,
                    Point::new(def_x, lane2_y),
                    deferred_w,
                    &format!("DEFERRED TAIL ({})", bisect.deferred.len()),
                    p,
                    None,
                );
            }
        }

        // --- Draw all clickable PR chips ---
        let hits = self.compute_hitboxes(bounds.size());
        for hit in &hits {
            let (fg, bg) = p.signal(hit.tone);
            let is_selected = self.selected_pr == Some(hit.pr_number);
            let is_hovered = state.hovered_pr == Some(hit.pr_number);
            let is_overlapping = self.overlapping_with_selected.contains(&hit.pr_number);

            frame.fill_rectangle(hit.rect.position(), hit.rect.size(), bg);
            let (stroke_color, stroke_w) = if is_selected {
                (p.foreground, 2.0)
            } else if is_overlapping {
                (p.danger, 1.8)
            } else if is_hovered || hit.is_barrier {
                (fg, 1.5)
            } else {
                (fg, 1.0)
            };
            frame.stroke(
                &Path::rectangle(hit.rect.position(), hit.rect.size()),
                Stroke::default()
                    .with_color(stroke_color)
                    .with_width(stroke_w),
            );
            frame.fill_text(Text {
                content: hit.label.clone(),
                position: Point::new(hit.rect.center_x(), hit.rect.center_y()),
                color: fg,
                size: Pixels(10.0),
                font: FONT_MONO_BOLD,
                horizontal_alignment: Horizontal::Center,
                vertical_alignment: Vertical::Center,
                ..Text::default()
            });
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) && state.hovered_pr.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

fn draw_panel_box(frame: &mut Frame, pos: Point, size: Size, fill: Color, border: Color) {
    frame.fill_rectangle(pos, size, fill);
    frame.stroke(
        &Path::rectangle(pos, size),
        Stroke::default().with_color(border).with_width(1.0),
    );
}

fn draw_header_strip(
    frame: &mut Frame,
    pos: Point,
    width: f32,
    title: &str,
    p: KilnPalette,
    accent: Option<Color>,
) {
    let strip_h = 22.0;
    frame.fill_rectangle(pos, Size::new(width, strip_h), p.accent);
    if let Some(acc) = accent {
        frame.fill_rectangle(pos, Size::new(3.0, strip_h), acc);
    }
    frame.stroke(
        &Path::line(
            Point::new(pos.x, pos.y + strip_h),
            Point::new(pos.x + width, pos.y + strip_h),
        ),
        Stroke::default().with_color(p.border).with_width(1.0),
    );
    frame.fill_text(Text {
        content: title.to_owned(),
        position: Point::new(pos.x + 8.0, pos.y + strip_h * 0.5),
        color: p.foreground,
        size: Pixels(9.5),
        font: FONT_MONO_BOLD,
        horizontal_alignment: Horizontal::Left,
        vertical_alignment: Vertical::Center,
        ..Text::default()
    });
}

fn draw_mono_text(
    frame: &mut Frame,
    content: &str,
    pos: Point,
    size: f32,
    color: Color,
    bold: bool,
) {
    frame.fill_text(Text {
        content: content.to_owned(),
        position: pos,
        color,
        size: Pixels(size),
        font: if bold { FONT_MONO_BOLD } else { FONT_MONO },
        horizontal_alignment: Horizontal::Left,
        vertical_alignment: Vertical::Center,
        ..Text::default()
    });
}

fn draw_arrow(frame: &mut Frame, x1: f32, x2: f32, y: f32, color: Color) {
    frame.stroke(
        &Path::line(Point::new(x1, y), Point::new(x2, y)),
        Stroke::default().with_color(color).with_width(1.5),
    );
    let tip = Path::new(|b| {
        b.move_to(Point::new(x2 - 5.0, y - 4.0));
        b.line_to(Point::new(x2, y));
        b.line_to(Point::new(x2 - 5.0, y + 4.0));
    });
    frame.stroke(&tip, Stroke::default().with_color(color).with_width(1.5));
}

fn clip_middle(raw: &str, max_chars: usize) -> String {
    let count = raw.chars().count();
    if count <= max_chars || max_chars < 6 {
        return raw.to_owned();
    }
    let tail_len = max_chars - 3;
    let tail: String = raw.chars().skip(count - tail_len).collect();
    format!("...{tail}")
}

/// Filter unified merge queue rows by active filter chip, global text query, and 8h green window.
pub(crate) fn filter_merge_queue_rows<'a>(
    rows: &'a [MergeQueueUnifiedRow],
    chip: MergeQueueFilter,
    text_filter: &str,
    now_ms: u64,
    green_window_ms: u64,
) -> Vec<&'a MergeQueueUnifiedRow> {
    rows.iter()
        .filter(|row| {
            let chip_ok = match chip {
                MergeQueueFilter::All => true,
                MergeQueueFilter::InFlight => row.kind.is_in_flight(),
                MergeQueueFilter::Queued => !row.kind.is_in_flight(),
                MergeQueueFilter::Skipped => {
                    matches!(
                        row.kind,
                        MergeQueueRowKind::Skipped | MergeQueueRowKind::Barrier
                    ) || row.entry.fifo_skips > 0
                }
                MergeQueueFilter::GreenUnder2h => {
                    let f =
                        compute_green_freshness(row.entry.last_green_ms, now_ms, green_window_ms);
                    f.expired || f.remaining_ms < MERGE_TRAIN_GREEN_WARN_MS
                }
            };
            chip_ok && merge_train_entry_matches_filter(&row.entry, text_filter)
        })
        .collect()
}

/// Return recent merge-train events ordered newest-first for the live audit feed.
pub(crate) fn order_recent_events_newest_first(
    events: &[MergeTrainEventView],
) -> Vec<&MergeTrainEventView> {
    let mut ordered: Vec<(usize, &MergeTrainEventView)> = events.iter().enumerate().collect();
    ordered.sort_by(|(idx_a, a), (idx_b, b)| {
        b.timestamp_ms
            .cmp(&a.timestamp_ms)
            .then_with(|| idx_b.cmp(idx_a))
    });
    ordered.into_iter().map(|(_, ev)| ev).collect()
}

/// Classify a merge train lifecycle event kind into its badge label & tone.
pub(crate) fn classify_merge_train_event_badge(kind: &str) -> (&'static str, SignalTone) {
    match kind.trim().to_ascii_lowercase().as_str() {
        "batch_landed" => ("LANDED", SignalTone::Success),
        "batch_planned" => ("PLANNED", SignalTone::Info),
        "enqueued" => ("ENQUEUED", SignalTone::Info),
        "mechanical_regenerated" => ("MECH_REGEN", SignalTone::Info),
        "batch_failed_bisecting" => ("BISECT", SignalTone::Warning),
        "target_moved" => ("DRIFT", SignalTone::Warning),
        "paused" => ("PAUSED", SignalTone::Warning),
        "resumed" => ("RESUMED", SignalTone::Success),
        "culprit_ejected" => ("EJECTED", SignalTone::Danger),
        "logic_conflict_kickback" => ("KICKBACK", SignalTone::Danger),
        "auto_dequeued" => ("SYNC_DEQ", SignalTone::Warning),
        "dequeued" => ("DEQUEUED", SignalTone::Warning),
        _ => ("EVENT", SignalTone::Queued),
    }
}

impl CockpitApp {
    pub(crate) fn view_merge_queue(&self, p: KilnPalette) -> Element<'_, Message> {
        let auth = self.caller_auth_context();
        let now_ms = self.snapshot.observed_at_ms;
        let actor = self.active_actor_label();
        let can_mutate = auth.is_connected()
            && auth.permits_action(ApiTokenAction::AdminControl)
            && actor.is_some();

        let Some(mt) = &self.snapshot.merge_train else {
            let empty_panel = container(
                column![
                    panel_header(
                        p,
                        "MERGE QUEUE (SPECULATIVE MERGE TRAIN)",
                        "GET /V1/MERGE-TRAIN/STATUS",
                    ),
                    horizontal_rule(1).style(theme::hairline_rule_style(p)),
                    container(
                        text("Merge train status unavailable (server has not exposed /v1/merge-train/status yet).")
                            .font(FONT_MONO)
                            .size(12)
                            .color(p.muted_foreground),
                    )
                    .padding([16, 16]),
                ],
            )
            .width(Length::Fill)
            .style(theme::framed_panel_style(p));
            return column![empty_panel].spacing(14).into();
        };

        let green_window_ms = mt
            .policy
            .as_ref()
            .map(|pol| pol.green_window_ms)
            .filter(|&w| w > 0)
            .unwrap_or(DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS);
        let batch_wait_ms = mt
            .policy
            .as_ref()
            .map(|pol| pol.batch_wait_ms)
            .filter(|&w| w > 0)
            .unwrap_or(DEFAULT_MERGE_TRAIN_BATCH_WAIT_MS);
        let max_fifo_skips = mt
            .policy
            .as_ref()
            .map(|pol| pol.max_fifo_skips)
            .filter(|&n| n > 0)
            .unwrap_or(DEFAULT_MERGE_TRAIN_MAX_FIFO_SKIPS);
        let allowlist = mt
            .policy
            .as_ref()
            .map(|pol| pol.allowlist_rules.as_slice())
            .unwrap_or(&[]);

        let unified_rows = project_merge_queue_rows(mt);
        let selected_row = self
            .mq_selected_pr
            .and_then(|pr| unified_rows.iter().find(|r| r.entry.pr_number == pr))
            .or_else(|| unified_rows.first());
        let selected_pr = selected_row.map(|r| r.entry.pr_number);

        let selected_path_info = selected_row.map(|row| {
            classify_pr_touched_paths(
                row.entry.pr_number,
                &row.entry.touched_paths,
                &unified_rows,
                allowlist,
            )
        });
        let overlapping_with_selected: BTreeSet<u64> = selected_path_info
            .as_ref()
            .map(|infos| {
                infos
                    .iter()
                    .flat_map(|info| info.overlapping_prs.iter().copied())
                    .collect()
            })
            .unwrap_or_default();

        // 1. Header & Action Bar
        let header_card = self.view_mq_header_card(
            p,
            mt,
            can_mutate,
            batch_wait_ms,
            max_fifo_skips,
            actor.clone(),
        );

        // 2. 6-KPI Telemetry Strip (covering all 12 metrics)
        let kpi_strip = view_mq_kpi_strip(p, mt);

        // 3. Interactive Speculative Train & Bisect Canvas
        let canvas_height = if mt.bisect.is_some() {
            CANVAS_HEIGHT_BISECT_LANE
        } else {
            CANVAS_HEIGHT_SINGLE_LANE
        };
        let canvas_subtitle = if mt.bisect.is_some() {
            "2-LANE BISECT ACTIVE · CLICK ANY PR BLOCK TO INSPECT"
        } else {
            "SPECULATIVE BATCH PIPELINE · CLICK ANY PR BLOCK TO INSPECT"
        };
        let train_canvas_card = container(column![
            panel_header(p, "SPECULATIVE TRAIN & BISECT TREE", canvas_subtitle),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(
                clipped_canvas(MergeTrainStripCanvas {
                    mt,
                    selected_pr,
                    overlapping_with_selected: overlapping_with_selected.clone(),
                    palette: p,
                })
                .width(Length::Fill)
                .height(Length::Fixed(canvas_height))
            )
            .width(Length::Fill)
            .height(Length::Fixed(canvas_height))
            .clip(true),
        ])
        .width(Length::Fill)
        .clip(true)
        .style(theme::framed_panel_style(p));

        // 4. Full-width Unified Queue Table above 2-column Inspector + Live Event Audit split
        //    so all 6 table columns stay spacious and legible down to 900px viewports.
        let table_card = self.view_mq_unified_table(
            p,
            mt,
            &unified_rows,
            selected_pr,
            &overlapping_with_selected,
            now_ms,
            green_window_ms,
            max_fifo_skips,
            can_mutate,
            actor.clone(),
        );
        let inspector_card = self.view_mq_inspector_card(
            p,
            selected_row,
            selected_path_info.as_deref().unwrap_or(&[]),
            now_ms,
            green_window_ms,
            max_fifo_skips,
            mt.queue.len(),
            can_mutate,
            actor,
        );
        let events_card = view_mq_events_card(p, &mt.recent_events);

        let detail_split = adaptive_split(inspector_card, events_card)
            .min_row_width(660.0)
            .spacing(14.0)
            .ratio(AdaptiveSplitRatio::Portions(11, 9));

        let mut page = column![header_card].spacing(14).width(Length::Fill);
        if self.mq_show_enqueue_form {
            page = page.push(self.view_mq_enqueue_drawer(p, mt));
        }
        page = page
            .push(kpi_strip)
            .push(train_canvas_card)
            .push(table_card)
            .push(detail_split);
        page.into()
    }

    fn view_mq_header_card(
        &self,
        p: KilnPalette,
        mt: &MergeTrainStatusView,
        can_mutate: bool,
        batch_wait_ms: u64,
        max_fifo_skips: u32,
        actor: Option<String>,
    ) -> Element<'_, Message> {
        let repo_label = mt.repository.as_deref().unwrap_or("unassigned");
        let base_sha = mt
            .target_base_sha
            .as_deref()
            .map_or_else(|| "pending".to_owned(), |s| abbreviate_id(s, 8));

        let status_badge = if mt.paused {
            signal_badge(p, SignalTone::Warning, "PAUSED".to_owned())
        } else if mt.bisect.is_some() || mt.active_batch_is_bisect {
            signal_badge(p, SignalTone::Warning, "BISECT".to_owned())
        } else {
            signal_badge(p, SignalTone::Success, "ACTIVE".to_owned())
        };

        let policy_label = match mt.policy.as_ref().map(|pol| pol.grouping_mode.as_str()) {
            Some(mode) if mode.eq_ignore_ascii_case("strict_fifo") => "STRICT FIFO".to_owned(),
            _ => format!("CONFLICT-AWARE · SKIPS<={max_fifo_skips}"),
        };

        let top_left: Vec<Element<'_, Message>> = vec![
            text(format!("{repo_label} -> {}", mt.target_branch))
                .font(FONT_MONO_BOLD)
                .size(13)
                .color(p.foreground)
                .wrapping(text::Wrapping::None)
                .into(),
            signal_badge(p, SignalTone::Queued, format!("BASE {base_sha}")),
            status_badge,
            signal_badge(p, SignalTone::Info, policy_label),
        ];

        let mut top_row = row![wrap_row(top_left).spacing(8.0).line_spacing(4.0)]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        if !can_mutate {
            top_row = top_row.push(signal_badge(p, SignalTone::Queued, "READ-ONLY".to_owned()));
        }

        let countdown_text = match &mt.next_batch_preview {
            Some(pv) if pv.flush_ready => format!(
                "NEXT AUTO-FLUSH: READY NOW (window {})",
                format_compact_duration_ms(batch_wait_ms)
            ),
            Some(pv) => format!(
                "NEXT AUTO-FLUSH: {} (of {})",
                format_compact_duration_ms(pv.wait_remaining_ms),
                format_compact_duration_ms(batch_wait_ms),
            ),
            None => format!(
                "NEXT AUTO-FLUSH: IDLE (window {})",
                format_compact_duration_ms(batch_wait_ms)
            ),
        };
        let countdown_color = match &mt.next_batch_preview {
            Some(pv) if pv.flush_ready => p.success,
            Some(_) => p.foreground,
            None => p.muted_foreground,
        };

        let auth = self.caller_auth_context();
        let actor_str = actor.as_deref().unwrap_or("");
        let pause_reason_val = {
            let trimmed = self.mq_pause_reason.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        };
        let has_active_batch = mt.active_batch.is_some() || mt.active_batch_id.is_some();
        let has_bisect =
            mt.bisect.is_some() || mt.bisect_phase.is_some() || mt.active_batch_is_bisect;
        let has_target_base_sha = mt
            .target_base_sha
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let flush_action = prove_merge_train_flush(
            &auth,
            mt.paused,
            has_active_batch,
            has_bisect,
            mt.queue.len(),
            has_target_base_sha,
        )
        .ok()
        .filter(|_| actor.is_some())
        .map(|witness| {
            Message::RequestMutation(PendingMutation::MergeTrainFlush {
                witness,
                actor: actor.clone(),
            })
        });

        let countdown_line = text(countdown_text)
            .font(FONT_MONO_BOLD)
            .size(11)
            .color(countdown_color)
            .wrapping(text::Wrapping::WordOrGlyph)
            .width(Length::Fill);

        let mut action_items: Vec<Element<'_, Message>> = Vec::new();

        if can_mutate && !mt.paused {
            action_items.push(
                text_input("Pause reason (optional)…", &self.mq_pause_reason)
                    .style(theme::input_style(p))
                    .on_input(Message::MergeQueuePauseReasonChanged)
                    .padding([5, 8])
                    .size(11)
                    .width(Length::Fixed(180.0))
                    .into(),
            );
        }

        action_items.push(
            button(
                text(if self.mq_show_enqueue_form {
                    "- ENQUEUE PR"
                } else {
                    "+ ENQUEUE PR"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, self.mq_show_enqueue_form))
            .padding([6, 10])
            .on_press_maybe(can_mutate.then_some(Message::ToggleMergeQueueEnqueueForm))
            .into(),
        );
        action_items.push(
            button(
                text("FLUSH BATCH")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([6, 10])
            .on_press_maybe(flush_action)
            .into(),
        );
        let pause_resume_btn: Element<'_, Message> = if mt.paused {
            let resume_action = prove_merge_train_resume(&auth, actor_str, mt.paused)
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::MergeTrainResume { witness })
                });
            button(
                text("RESUME TRAIN")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([6, 11])
            .on_press_maybe(resume_action)
            .into()
        } else {
            let pause_action = prove_merge_train_pause(&auth, actor_str, mt.paused)
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::MergeTrainPause {
                        witness,
                        reason: pause_reason_val,
                    })
                });
            button(
                text("PAUSE TRAIN")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::danger_button_style(p))
            .padding([6, 11])
            .on_press_maybe(pause_action)
            .into()
        };
        action_items.push(pause_resume_btn);

        let mut body = column![
            top_row,
            countdown_line,
            wrap_row(action_items).spacing(8.0).line_spacing(6.0),
        ]
        .spacing(8);
        if mt.paused && (mt.paused_by.is_some() || mt.paused_reason.is_some()) {
            let by = mt.paused_by.as_deref().unwrap_or("operator");
            let reason_suffix = mt
                .paused_reason
                .as_deref()
                .map(|r| format!("  ·  {r}"))
                .unwrap_or_default();
            body = body.push(
                text(format!("PAUSED BY {by}{reason_suffix}"))
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.warning),
            );
        }

        container(body)
            .padding([12, 16])
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    fn view_mq_enqueue_drawer(
        &self,
        p: KilnPalette,
        mt: &MergeTrainStatusView,
    ) -> Element<'_, Message> {
        let form = &self.mq_enqueue_form;
        let can_submit_enqueue = self.prove_merge_train_enqueue_form().is_ok();
        let repo_placeholder = mt.repository.as_deref().unwrap_or("onixresearch/kiln");
        let row1 = row![
            text_input("PR # (e.g. 412)", &form.pr_number)
                .style(theme::input_style(p))
                .on_input(Message::MergeQueueEnqueuePrChanged)
                .padding([6, 8])
                .size(11)
                .width(Length::Fixed(110.0)),
            text_input(repo_placeholder, &form.repository)
                .style(theme::input_style(p))
                .on_input(Message::MergeQueueEnqueueRepoChanged)
                .padding([6, 8])
                .size(11)
                .width(Length::FillPortion(2)),
            text_input("dev", &form.target_branch)
                .style(theme::input_style(p))
                .on_input(Message::MergeQueueEnqueueBranchChanged)
                .padding([6, 8])
                .size(11)
                .width(Length::Fixed(96.0)),
            text_input("Head SHA (7+ hex)", &form.head_sha)
                .style(theme::input_style(p))
                .on_input(Message::MergeQueueEnqueueShaChanged)
                .padding([6, 8])
                .size(11)
                .width(Length::FillPortion(2)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let row2 = row![
            text_input("Author", &form.author)
                .style(theme::input_style(p))
                .on_input(Message::MergeQueueEnqueueAuthorChanged)
                .padding([6, 8])
                .size(11)
                .width(Length::FillPortion(2)),
            text_input("Change ID (optional)", &form.change_id)
                .style(theme::input_style(p))
                .on_input(Message::MergeQueueEnqueueChangeIdChanged)
                .padding([6, 8])
                .size(11)
                .width(Length::FillPortion(2)),
            text_input("Touched paths (comma-separated)", &form.touched_paths)
                .style(theme::input_style(p))
                .on_input(Message::MergeQueueEnqueuePathsChanged)
                .padding([6, 8])
                .size(11)
                .width(Length::FillPortion(4)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let row3 = row![
            button(
                text(if form.reviewed {
                    "REVIEWED [OK]"
                } else {
                    "REVIEWED ?"
                })
                .font(FONT_MONO_BOLD)
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, form.reviewed))
            .padding([6, 10])
            .on_press(Message::ToggleMergeQueueEnqueueReviewed),
            horizontal_space(),
            button(
                text("ENQUEUE PR")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::primary_button_style(p))
            .padding([6, 12])
            .on_press_maybe(can_submit_enqueue.then_some(Message::SubmitMergeQueueEnqueue)),
            button(
                text("CANCEL")
                    .font(FONT_MONO)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::secondary_button_style(p))
            .padding([6, 10])
            .on_press(Message::ToggleMergeQueueEnqueueForm),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        container(column![
            panel_header(
                p,
                "ENQUEUE PULL REQUEST",
                "POST /V1/MERGE-TRAIN/ENQUEUE · DEV-ONLY GUARD",
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            container(column![row1, row2, row3].spacing(8)).padding([10, 14]),
        ])
        .width(Length::Fill)
        .style(theme::framed_panel_style(p))
        .into()
    }

    #[allow(clippy::too_many_arguments)]
    fn view_mq_unified_table(
        &self,
        p: KilnPalette,
        mt: &MergeTrainStatusView,
        all_rows: &[MergeQueueUnifiedRow],
        selected_pr: Option<u64>,
        overlapping_with_selected: &BTreeSet<u64>,
        now_ms: u64,
        green_window_ms: u64,
        max_fifo_skips: u32,
        can_mutate: bool,
        actor: Option<String>,
    ) -> Element<'_, Message> {
        let filtered = filter_merge_queue_rows(
            all_rows,
            self.mq_filter,
            &self.filter,
            now_ms,
            green_window_ms,
        );

        let count_all = all_rows.len();
        let count_in_flight = all_rows.iter().filter(|r| r.kind.is_in_flight()).count();
        let count_queued = all_rows.iter().filter(|r| !r.kind.is_in_flight()).count();
        let count_skipped = all_rows
            .iter()
            .filter(|r| {
                matches!(
                    r.kind,
                    MergeQueueRowKind::Skipped | MergeQueueRowKind::Barrier
                ) || r.entry.fifo_skips > 0
            })
            .count();
        let count_green_warn = all_rows
            .iter()
            .filter(|r| {
                let f = compute_green_freshness(r.entry.last_green_ms, now_ms, green_window_ms);
                f.expired || f.remaining_ms < MERGE_TRAIN_GREEN_WARN_MS
            })
            .count();

        let filter_chip = |label: String, chip: MergeQueueFilter| {
            let active = self.mq_filter == chip;
            button(
                text(label)
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::action_button_style(p, active))
            .padding([4, 9])
            .on_press(Message::SetMergeQueueFilter(chip))
        };

        let chips_bar = container(
            wrap_row(vec![
                filter_chip(format!("ALL ({count_all})"), MergeQueueFilter::All).into(),
                filter_chip(
                    format!("IN-FLIGHT ({count_in_flight})"),
                    MergeQueueFilter::InFlight,
                )
                .into(),
                filter_chip(format!("QUEUED ({count_queued})"), MergeQueueFilter::Queued).into(),
                filter_chip(
                    format!("SKIPPED ({count_skipped})"),
                    MergeQueueFilter::Skipped,
                )
                .into(),
                filter_chip(
                    format!("GREEN<2H ({count_green_warn})"),
                    MergeQueueFilter::GreenUnder2h,
                )
                .into(),
            ])
            .spacing(6.0)
            .line_spacing(6.0),
        )
        .padding([8, 14])
        .width(Length::Fill);

        let col_head = container(
            row![
                text("STATE")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .width(Length::Fixed(56.0)),
                text("POS")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .width(Length::Fixed(34.0)),
                text("PR / AUTHOR")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .width(Length::FillPortion(3)),
                text("SKIPS")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .width(Length::Fixed(38.0)),
                text("8H GREEN")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .width(Length::FillPortion(3)),
                text("ACTIONS")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground)
                    .width(Length::Fixed(128.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .style(theme::table_head_style(p));

        let mut panel = column![
            panel_header(
                p,
                "QUEUE & IN-FLIGHT ENTRIES",
                format!("{} SHOWN / {} TOTAL", filtered.len(), all_rows.len()),
            ),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            chips_bar,
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
            col_head,
        ];

        let auth = self.caller_auth_context();
        let actor_str = actor.as_deref().unwrap_or("");
        let queue_len = mt.queue.len();
        for row_item in &filtered {
            panel = panel.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));

            let pr = row_item.entry.pr_number;
            let is_selected = selected_pr == Some(pr);
            let is_overlapping = overlapping_with_selected.contains(&pr);
            let freshness =
                compute_green_freshness(row_item.entry.last_green_ms, now_ms, green_window_ms);

            let pos_label = match row_item.position {
                Some(pos) => format!("#{pos}"),
                None if row_item.kind == MergeQueueRowKind::Deferred => "DEF".to_owned(),
                None => "RUN".to_owned(),
            };
            let skips_label = format!("{}/{max_fifo_skips}", row_item.entry.fifo_skips);
            let skips_color = if row_item.is_barrier || row_item.entry.fifo_skips >= max_fifo_skips
            {
                p.danger
            } else if row_item.entry.fifo_skips > 0 {
                p.warning
            } else {
                p.muted_foreground
            };

            let freshness_text = if freshness.expired {
                "STALE".to_owned()
            } else {
                format!(
                    "{} left",
                    format_compact_duration_ms(freshness.remaining_ms)
                )
            };
            let freshness_color = match freshness.tone {
                SignalTone::Danger => p.danger,
                SignalTone::Warning => p.warning,
                _ => p.muted_foreground,
            };

            let author_line = if is_overlapping {
                format!("@{} · OVERLAP", row_item.entry.author)
            } else {
                format!("@{}", row_item.entry.author)
            };

            let select_area = button(
                row![
                    container(signal_badge(
                        p,
                        row_item.kind.tone(),
                        row_item.kind.badge_label().to_owned()
                    ))
                    .width(Length::Fixed(56.0)),
                    text(pos_label)
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .color(if row_item.kind.is_in_flight() {
                            p.info
                        } else {
                            p.muted_foreground
                        })
                        .width(Length::Fixed(34.0)),
                    column![
                        text(format!("PR #{pr}"))
                            .font(FONT_MONO_BOLD)
                            .size(12)
                            .color(p.foreground),
                        text(author_line)
                            .font(FONT_MONO)
                            .size(10)
                            .color(if is_overlapping {
                                p.danger
                            } else {
                                p.muted_foreground
                            })
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(1)
                    .width(Length::FillPortion(3)),
                    text(skips_label)
                        .font(FONT_MONO_BOLD)
                        .size(11)
                        .color(skips_color)
                        .width(Length::Fixed(38.0)),
                    column![
                        progress_bar(0.0..=100.0, freshness.bar_pct)
                            .style(theme::meter_bar_style(p, freshness.bar_pct))
                            .height(Length::Fixed(8.0)),
                        text(freshness_text)
                            .font(FONT_MONO)
                            .size(9)
                            .color(freshness_color),
                    ]
                    .spacing(3)
                    .width(Length::FillPortion(3)),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .style(theme::row_select_button_style(p, is_selected))
            .padding([6, 6])
            .width(Length::Fill)
            .on_press(Message::SelectMergeQueuePr(Some(pr)));

            let mut actions = row![horizontal_space()]
                .spacing(4)
                .align_y(Alignment::Center)
                .width(Length::Fill);
            if let Some(pos) = row_item.position {
                let up_action = prove_merge_train_reorder(
                    &auth,
                    actor_str,
                    pr,
                    Some(pos),
                    pos.saturating_sub(1),
                    queue_len,
                )
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::MergeTrainReorder { witness })
                });
                let down_action = prove_merge_train_reorder(
                    &auth,
                    actor_str,
                    pr,
                    Some(pos),
                    pos.saturating_add(1),
                    queue_len,
                )
                .ok()
                .map(|witness| {
                    Message::RequestMutation(PendingMutation::MergeTrainReorder { witness })
                });
                let top_action =
                    prove_merge_train_reorder(&auth, actor_str, pr, Some(pos), 1, queue_len)
                        .ok()
                        .map(|witness| {
                            Message::RequestMutation(PendingMutation::MergeTrainReorder { witness })
                        });
                actions = actions
                    .push(
                        button(
                            text("UP")
                                .font(FONT_MONO_BOLD)
                                .size(9)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([4, 5])
                        .on_press_maybe(up_action),
                    )
                    .push(
                        button(
                            text("DN")
                                .font(FONT_MONO_BOLD)
                                .size(9)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([4, 5])
                        .on_press_maybe(down_action),
                    )
                    .push(
                        button(
                            text("TOP")
                                .font(FONT_MONO_BOLD)
                                .size(9)
                                .wrapping(text::Wrapping::None),
                        )
                        .style(theme::secondary_button_style(p))
                        .padding([4, 5])
                        .on_press_maybe(top_action),
                    );
            }

            actions = actions.push(
                button(
                    text("EJ")
                        .font(FONT_MONO_BOLD)
                        .size(9)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::danger_button_style(p))
                .padding([4, 6])
                .on_press_maybe(can_mutate.then_some(Message::OpenMergeQueueEjectConfirm(pr))),
            );

            let full_row = row![select_area, container(actions).width(Length::Fixed(128.0))]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);

            panel = panel.push(container(full_row).padding([2, 6]).width(Length::Fill));

            if row_item.is_barrier {
                panel = panel.push(
                    container(
                        text(format!(
                            "  ^ anti-starvation barrier ({}/{max_fifo_skips} skips): blocks later conflict-aware jumps",
                            row_item.entry.fifo_skips
                        ))
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.danger),
                    )
                    .padding([2, 14])
                    .width(Length::Fill),
                );
            }
        }

        if filtered.is_empty() {
            let empty_msg = if all_rows.is_empty() {
                "Merge queue is empty (no active batch, bisect, or queued PRs)."
            } else {
                "No PRs match the active filter."
            };
            panel = panel
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
                .push(
                    container(
                        text(empty_msg)
                            .font(FONT_MONO)
                            .size(11)
                            .color(p.muted_foreground),
                    )
                    .padding([12, 16])
                    .width(Length::Fill),
                );
        }

        container(panel)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }

    #[allow(clippy::too_many_arguments)]
    fn view_mq_inspector_card(
        &self,
        p: KilnPalette,
        selected_row: Option<&MergeQueueUnifiedRow>,
        path_infos: &[crate::core::PathOverlapInfo],
        now_ms: u64,
        green_window_ms: u64,
        max_fifo_skips: u32,
        queue_len: usize,
        can_mutate: bool,
        actor: Option<String>,
    ) -> Element<'_, Message> {
        let mut card = column![
            panel_header(p, "PR INSPECTOR & PATH OVERLAP", "TIER-3 EJECT GUARD"),
            horizontal_rule(1).style(theme::hairline_rule_style(p)),
        ];

        let Some(row_item) = selected_row else {
            card = card.push(
                container(
                    text("Select any PR in the train or queue to inspect touched paths, CI freshness, and controls.")
                        .font(FONT_MONO)
                        .size(11)
                        .color(p.muted_foreground),
                )
                .padding([12, 14]),
            );
            return container(card)
                .width(Length::Fill)
                .style(theme::framed_panel_style(p))
                .into();
        };

        let entry = &row_item.entry;
        let pr = entry.pr_number;
        let short_sha = if entry.head_sha.is_empty() {
            "n/a".to_owned()
        } else {
            abbreviate_id(&entry.head_sha, 10)
        };
        let freshness = compute_green_freshness(entry.last_green_ms, now_ms, green_window_ms);
        let enqueued_age = if entry.enqueued_at_ms > 0 {
            format!(
                "{} ago",
                format_compact_duration_ms(now_ms.saturating_sub(entry.enqueued_at_ms))
            )
        } else {
            "n/a".to_owned()
        };
        let pos_meta = match row_item.position {
            Some(pos) => format!("pos #{pos}"),
            None => row_item.kind.badge_label().to_owned(),
        };

        let pr_badge_items: Vec<Element<'_, Message>> = vec![
            text(format!("PR #{pr}"))
                .font(FONT_MONO_BOLD)
                .size(13)
                .color(p.foreground)
                .wrapping(text::Wrapping::None)
                .into(),
            signal_badge(
                p,
                row_item.kind.tone(),
                row_item.kind.badge_label().to_owned(),
            ),
            signal_badge(
                p,
                if entry.reviewed {
                    SignalTone::Success
                } else {
                    SignalTone::Danger
                },
                if entry.reviewed {
                    "REVIEWED".to_owned()
                } else {
                    "UNREVIEWED".to_owned()
                },
            ),
        ];

        let mut body = column![
            wrap_row(pr_badge_items).spacing(6.0).line_spacing(4.0),
            text(format!("{pos_meta} · @{} · {short_sha}", entry.author))
                .font(FONT_MONO)
                .size(11)
                .color(p.muted_foreground)
                .wrapping(text::Wrapping::WordOrGlyph),
            text(format!(
                "Change: {}  ·  Enqueued: {enqueued_age}",
                entry
                    .change_id
                    .as_deref()
                    .map_or_else(|| "none".to_owned(), |c| abbreviate_id(c, 14)),
            ))
            .font(FONT_MONO)
            .size(10)
            .color(p.muted_foreground),
            text(format!(
                "Green CI: {} / {} ({}) · Skips: {}/{max_fifo_skips}",
                format_compact_duration_ms(freshness.age_ms),
                format_compact_duration_ms(freshness.window_ms),
                if freshness.expired {
                    "EXPIRED".to_owned()
                } else {
                    format!(
                        "{} left",
                        format_compact_duration_ms(freshness.remaining_ms)
                    )
                },
                entry.fifo_skips,
            ))
            .font(FONT_MONO)
            .size(10)
            .color(match freshness.tone {
                SignalTone::Danger => p.danger,
                SignalTone::Warning => p.warning,
                _ => p.foreground,
            }),
        ]
        .spacing(5);

        // Touched paths classification
        body = body
            .push(horizontal_rule(1).style(theme::hairline_rule_style(p)))
            .push(
                text(format!("TOUCHED PATHS ({})", path_infos.len()))
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.muted_foreground),
            );

        if path_infos.is_empty() {
            body = body.push(
                text(
                    "No touched_paths recorded (treated as opaque under conflict-aware grouping).",
                )
                .font(FONT_MONO)
                .size(10)
                .color(p.muted_foreground),
            );
        } else {
            for info in path_infos.iter().take(12) {
                let (prefix, suffix, color) = if let Some(regen_id) = &info.autofix_regenerator {
                    ("~", format!(" [AUTOFIX: {regen_id}]"), p.info)
                } else if !info.overlapping_prs.is_empty() {
                    let list = info
                        .overlapping_prs
                        .iter()
                        .map(|n| format!("#{n}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    ("!", format!(" OVERLAPS {list}"), p.danger)
                } else {
                    (".", String::new(), p.foreground)
                };
                body = body.push(
                    text(format!("{prefix} {}{suffix}", info.path))
                        .font(FONT_MONO)
                        .size(10)
                        .color(color)
                        .wrapping(text::Wrapping::WordOrGlyph),
                );
            }
            if path_infos.len() > 12 {
                body = body.push(
                    text(format!("… +{} more paths", path_infos.len() - 12))
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground),
                );
            }
        }

        // Inline Reorder & Eject Controls
        let auth = self.caller_auth_context();
        let actor_str = actor.as_deref().unwrap_or("");
        body = body.push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
        let mut reorder_items: Vec<Element<'_, Message>> = Vec::new();
        if let Some(pos) = row_item.position {
            let can_submit_reorder = self.prove_merge_train_reorder_input(pr).is_ok();
            let top_action =
                prove_merge_train_reorder(&auth, actor_str, pr, Some(pos), 1, queue_len)
                    .ok()
                    .map(|witness| {
                        Message::RequestMutation(PendingMutation::MergeTrainReorder { witness })
                    });
            reorder_items.extend([
                text("POS")
                    .font(FONT_MONO)
                    .size(10)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None)
                    .into(),
                text_input(&format!("{pos}"), &self.mq_reorder_pos_input)
                    .style(theme::input_style(p))
                    .on_input(Message::MergeQueueReorderPosChanged)
                    .padding([4, 6])
                    .size(11)
                    .width(Length::Fixed(46.0))
                    .into(),
                button(
                    text("REORDER")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 8])
                .on_press_maybe(can_submit_reorder.then_some(Message::SubmitMergeQueueReorder(pr)))
                .into(),
                button(
                    text("TOP")
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .wrapping(text::Wrapping::None),
                )
                .style(theme::secondary_button_style(p))
                .padding([5, 8])
                .on_press_maybe(top_action)
                .into(),
            ]);
        }
        let ctrl_row = row![
            wrap_row(reorder_items).spacing(6.0).line_spacing(6.0),
            button(
                text("EJECT…")
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .wrapping(text::Wrapping::None),
            )
            .style(theme::danger_button_style(p))
            .padding([5, 10])
            .on_press_maybe(can_mutate.then_some(Message::OpenMergeQueueEjectConfirm(pr))),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        body = body.push(ctrl_row);

        // Tier-3 Eject Confirmation Panel (required reason + in-flight unwind danger banner)
        if self.mq_eject_confirm_open {
            let can_confirm_eject = self.prove_merge_train_eject(pr).is_ok();
            let mut eject_box = column![
                text(format!("TIER-3 CONFIRMATION · DEQUEUE / EJECT PR #{pr}"))
                    .font(FONT_MONO_BOLD)
                    .size(10)
                    .color(p.danger),
            ]
            .spacing(6);

            if row_item.will_unwind_on_eject {
                let batch_label = row_item.batch_id.as_deref().map_or_else(
                    || "active batch".to_owned(),
                    |b| format!("batch {}", abbreviate_id(b, 12)),
                );
                eject_box = eject_box.push(
                    container(
                        text(format!(
                            "DANGER: Ejecting in-flight PR #{pr} will CANCEL {batch_label} CI and unwind the merge train!"
                        ))
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.danger)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    )
                    .padding([6, 8])
                    .width(Length::Fill)
                    .style(theme::error_banner_style(p)),
                );
            }

            eject_box = eject_box
                .push(
                    text_input(
                        "Required eject reason (audit trail)…",
                        &self.mq_eject_reason,
                    )
                    .style(theme::input_style(p))
                    .on_input(Message::MergeQueueEjectReasonChanged)
                    .padding([6, 8])
                    .size(11)
                    .width(Length::Fill),
                )
                .push(
                    row![
                        button(text("CONFIRM EJECT").font(FONT_MONO_BOLD).size(10))
                            .style(theme::danger_button_style(p))
                            .padding([5, 10])
                            .on_press_maybe(
                                can_confirm_eject.then_some(Message::SubmitMergeQueueEject(pr))
                            ),
                        button(text("CANCEL").font(FONT_MONO).size(10))
                            .style(theme::secondary_button_style(p))
                            .padding([5, 10])
                            .on_press(Message::CloseMergeQueueEjectConfirm),
                    ]
                    .spacing(6),
                );

            body = body.push(
                container(eject_box)
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(theme::confirm_banner_style(p)),
            );
        }

        card = card.push(container(body).padding([10, 14]).width(Length::Fill));
        container(card)
            .width(Length::Fill)
            .style(theme::framed_panel_style(p))
            .into()
    }
}

fn view_mq_kpi_strip<'a>(p: KilnPalette, mt: &'a MergeTrainStatusView) -> Element<'a, Message> {
    let m = &mt.metrics;
    let in_flight = merge_train_in_flight_count(mt);
    let queued = mt.queue.len();
    let avg_wait_ms = m.total_wait_ms.checked_div(m.landed_total).unwrap_or(0);
    let ejected_total = m
        .bisect_ejected_total
        .saturating_add(m.logic_kickback_total);

    let kpi_cell = |label: &'static str, primary: String, sub: String, val_color: Color| {
        container(
            column![
                text(label)
                    .font(FONT_MONO)
                    .size(9)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::None),
                text(primary)
                    .font(FONT_MONO_BOLD)
                    .size(14)
                    .color(val_color)
                    .wrapping(text::Wrapping::WordOrGlyph),
                text(sub)
                    .font(FONT_MONO)
                    .size(9)
                    .color(p.muted_foreground)
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(2),
        )
        .padding([7, 10])
        .width(Length::FillPortion(1))
    };

    let row_top = row![
        kpi_cell(
            "IN-FLIGHT / Q",
            format!("{in_flight} RUN / {queued} WAIT"),
            format!("{} enqueued total", m.enqueued_total),
            if in_flight > 0 { p.info } else { p.foreground },
        ),
        vertical_rule(1).style(theme::hairline_rule_style(p)),
        kpi_cell(
            "LANDED (AVG WAIT)",
            format!(
                "{} ({})",
                m.landed_total,
                format_compact_duration_ms(avg_wait_ms)
            ),
            format!("total wait {}", format_compact_duration_ms(m.total_wait_ms)),
            if m.landed_total > 0 {
                p.success
            } else {
                p.foreground
            },
        ),
        vertical_rule(1).style(theme::hairline_rule_style(p)),
        kpi_cell(
            "CI RUNS / DRIFT",
            format!(
                "{} / {} drift",
                m.batch_ci_runs_total, m.target_drift_invalidations_total
            ),
            "speculative runs / target moves".to_owned(),
            if m.target_drift_invalidations_total > 0 {
                p.warning
            } else {
                p.foreground
            },
        ),
    ]
    .height(Length::Fixed(76.0))
    .width(Length::Fill);

    let row_bottom = row![
        kpi_cell(
            "EJECTED (PAIR)",
            format!(
                "{ejected_total} ({} pair)",
                m.interacting_pair_ejected_total
            ),
            format!(
                "{} bisect · {} logic",
                m.bisect_ejected_total, m.logic_kickback_total
            ),
            if ejected_total > 0 {
                p.danger
            } else {
                p.foreground
            },
        ),
        vertical_rule(1).style(theme::hairline_rule_style(p)),
        kpi_cell(
            "AUTOFIX / ITER",
            format!(
                "{} / {} iter",
                m.mechanical_autofix_total, m.conflict_iterations_total
            ),
            "allowlisted mechanical regen".to_owned(),
            if m.mechanical_autofix_total > 0 {
                p.info
            } else {
                p.foreground
            },
        ),
        vertical_rule(1).style(theme::hairline_rule_style(p)),
        kpi_cell(
            "REORDERS / SYNC",
            format!(
                "{} / {} sync",
                m.conflict_aware_reorders_total, m.auto_dequeued_sync_total
            ),
            "conflict jumps / force-push deq".to_owned(),
            if m.conflict_aware_reorders_total > 0 {
                p.info
            } else {
                p.foreground
            },
        ),
    ]
    .height(Length::Fixed(76.0))
    .width(Length::Fill);

    container(column![
        row_top,
        horizontal_rule(1).style(theme::hairline_rule_style(p)),
        row_bottom,
    ])
    .width(Length::Fill)
    .style(theme::framed_panel_style(p))
    .into()
}

fn view_mq_events_card<'a>(
    p: KilnPalette,
    events: &'a [MergeTrainEventView],
) -> Element<'a, Message> {
    let ordered = order_recent_events_newest_first(events);
    let mut card = column![
        panel_header(
            p,
            "LIVE EVENTS & HOOKS",
            format!("{} EVENTS (NEWEST FIRST)", ordered.len()),
        ),
        horizontal_rule(1).style(theme::hairline_rule_style(p)),
    ];

    if ordered.is_empty() {
        card = card.push(
            container(
                text("No lifecycle events recorded yet.")
                    .font(FONT_MONO)
                    .size(11)
                    .color(p.muted_foreground),
            )
            .padding([10, 14]),
        );
    } else {
        for ev in ordered.into_iter().take(24) {
            let (badge_label, tone) = classify_merge_train_event_badge(&ev.kind);
            let ts = format_utc_hms_ms(ev.timestamp_ms);
            let mut summary_parts = Vec::new();
            if let Some(bid) = &ev.batch_id {
                summary_parts.push(abbreviate_id(bid, 10));
            }
            if !ev.pr_numbers.is_empty() {
                let prs = ev
                    .pr_numbers
                    .iter()
                    .map(|n| format!("#{n}"))
                    .collect::<Vec<_>>()
                    .join(",");
                summary_parts.push(format!("[{prs}]"));
            }
            if let Some(sha) = &ev.landed_sha {
                summary_parts.push(format!("->{}", abbreviate_id(sha, 7)));
            }
            if let Some(actor) = &ev.actor {
                summary_parts.push(format!("by {actor}"));
            }

            let mut ev_col = column![
                row![
                    text(ts)
                        .font(FONT_MONO)
                        .size(10)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::None),
                    signal_badge(p, tone, badge_label.to_owned()),
                    text(summary_parts.join(" "))
                        .font(FONT_MONO_BOLD)
                        .size(10)
                        .color(p.foreground)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            ]
            .spacing(2);

            if let Some(details) = &ev.details {
                ev_col = ev_col.push(
                    text(details.as_str())
                        .font(FONT_SANS)
                        .size(11)
                        .color(p.muted_foreground)
                        .wrapping(text::Wrapping::WordOrGlyph),
                );
            }
            if !ev.conflicts.is_empty() {
                let conflict_list = ev
                    .conflicts
                    .iter()
                    .take(3)
                    .map(|c| match c.line {
                        Some(l) => format!("{}:{l}", c.path),
                        None => c.path.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                ev_col = ev_col.push(
                    text(format!("conflicts: {conflict_list}"))
                        .font(FONT_MONO)
                        .size(9)
                        .color(p.danger),
                );
            }

            card = card
                .push(container(ev_col).padding([6, 12]).width(Length::Fill))
                .push(horizontal_rule(1).style(theme::hairline_rule_style(p)));
        }
    }

    container(card)
        .width(Length::Fill)
        .style(theme::framed_panel_style(p))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{
        MergeTrainActiveBatchView, MergeTrainBisectView, MergeTrainEntryView,
        MergeTrainNextBatchPreviewView, MergeTrainPolicySummaryView,
        MergeTrainSkippedPrPreviewView,
    };

    fn sample_entry(
        pr: u64,
        author: &str,
        last_green_ms: u64,
        fifo_skips: u32,
    ) -> MergeTrainEntryView {
        MergeTrainEntryView {
            position: usize::try_from(pr).unwrap_or(1),
            pr_number: pr,
            repository: "onixresearch/kiln".to_owned(),
            target_branch: "dev".to_owned(),
            head_sha: format!("deadbeef{pr:04}"),
            change_id: None,
            author: author.to_owned(),
            reviewed: true,
            status: "queued".to_owned(),
            last_green_ms,
            enqueued_at_ms: 1_000,
            touched_paths: vec![format!("src/pr_{pr}.rs")],
            fifo_skips,
        }
    }

    #[test]
    fn filter_merge_queue_rows_handles_in_flight_queued_skipped_and_green_under_2h() {
        let now_ms = 28_800_000; // 8h
        let mt = MergeTrainStatusView {
            target_branch: "dev".to_owned(),
            active_batch_id: Some("mtb-1".to_owned()),
            active_batch_prs: vec![401],
            active_batch: Some(MergeTrainActiveBatchView {
                batch_id: "mtb-1".to_owned(),
                repository: "onixresearch/kiln".to_owned(),
                target_branch: "dev".to_owned(),
                base_sha: "aaaa1111".to_owned(),
                entries: vec![sample_entry(401, "britton", now_ms - 1_000_000, 0)],
                planned_at_ms: 1_000,
                is_bisect_probe: false,
                conflict_iterations: 1,
            }),
            queue: vec![
                sample_entry(406, "bob", now_ms - 1_000_000, 0),
                sample_entry(407, "alice", now_ms - (7 * 3_600_000), 2), // 1h remaining (<2h)
                sample_entry(409, "dave", now_ms - (7 * 3_600_000 + 2_400_000), 3), // 20m remaining + barrier
            ],
            policy: Some(MergeTrainPolicySummaryView {
                grouping_mode: "conflict_aware".to_owned(),
                max_fifo_skips: 3,
                green_window_ms: DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
                ..MergeTrainPolicySummaryView::default()
            }),
            next_batch_preview: Some(MergeTrainNextBatchPreviewView {
                planned_prs: vec![406],
                skipped_prs: vec![MergeTrainSkippedPrPreviewView {
                    pr_number: 407,
                    overlapping_paths: vec!["src/api.rs".to_owned()],
                    overlapping_prs: vec![406],
                    fifo_skips: 2,
                    is_barrier: false,
                }],
                barrier_pr: Some(409),
                wait_remaining_ms: 600_000,
                flush_ready: false,
            }),
            ..MergeTrainStatusView::default()
        };

        let unified = project_merge_queue_rows(&mt);
        assert_eq!(unified.len(), 4);

        let in_flight = filter_merge_queue_rows(
            &unified,
            MergeQueueFilter::InFlight,
            "",
            now_ms,
            DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
        );
        assert_eq!(in_flight.len(), 1);
        assert_eq!(in_flight.first().map(|r| r.entry.pr_number), Some(401));

        let queued = filter_merge_queue_rows(
            &unified,
            MergeQueueFilter::Queued,
            "",
            now_ms,
            DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
        );
        assert_eq!(queued.len(), 3);

        let skipped = filter_merge_queue_rows(
            &unified,
            MergeQueueFilter::Skipped,
            "",
            now_ms,
            DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
        );
        assert_eq!(skipped.len(), 2);

        let green_warn = filter_merge_queue_rows(
            &unified,
            MergeQueueFilter::GreenUnder2h,
            "",
            now_ms,
            DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
        );
        assert_eq!(green_warn.len(), 2);

        let by_author = filter_merge_queue_rows(
            &unified,
            MergeQueueFilter::All,
            "alice",
            now_ms,
            DEFAULT_MERGE_TRAIN_GREEN_WINDOW_MS,
        );
        assert_eq!(by_author.len(), 1);
        assert_eq!(by_author.first().map(|r| r.entry.pr_number), Some(407));
    }

    #[test]
    fn recent_events_order_newest_first_and_canvas_hitboxes_include_bisect_lane() {
        let events = vec![
            MergeTrainEventView {
                kind: "enqueued".to_owned(),
                timestamp_ms: 1_000,
                ..MergeTrainEventView::default()
            },
            MergeTrainEventView {
                kind: "batch_landed".to_owned(),
                timestamp_ms: 3_000,
                ..MergeTrainEventView::default()
            },
            MergeTrainEventView {
                kind: "culprit_ejected".to_owned(),
                timestamp_ms: 2_000,
                ..MergeTrainEventView::default()
            },
        ];
        let ordered = order_recent_events_newest_first(&events);
        assert_eq!(
            ordered.first().map(|e| e.kind.as_str()),
            Some("batch_landed")
        );
        assert_eq!(
            ordered.get(1).map(|e| e.kind.as_str()),
            Some("culprit_ejected")
        );
        assert_eq!(ordered.get(2).map(|e| e.kind.as_str()), Some("enqueued"));

        let mt = MergeTrainStatusView {
            target_branch: "dev".to_owned(),
            active_batch_id: Some("mtb-9".to_owned()),
            active_batch_prs: vec![399],
            active_batch_is_bisect: true,
            bisect: Some(MergeTrainBisectView {
                root_batch_id: "mtb-8".to_owned(),
                base_sha: "a1b2c3d4".to_owned(),
                phase: MergeTrainBisectPhaseView::PairProbeSecond {
                    first: sample_entry(398, "bob", 10_000, 0),
                    first_landed_sha: "e4d1c2b3".to_owned(),
                    first_completed_at_ms: 11_000,
                    first_conflict_iterations: 0,
                    second: sample_entry(399, "alice", 10_000, 0),
                },
                deferred: vec![sample_entry(400, "carol", 10_000, 0)],
            }),
            ..MergeTrainStatusView::default()
        };
        let overlap = BTreeSet::new();
        let canvas = MergeTrainStripCanvas {
            mt: &mt,
            selected_pr: Some(399),
            overlapping_with_selected: overlap,
            palette: KilnPalette::dark(),
        };
        let hits = canvas.compute_hitboxes(Size::new(960.0, CANVAS_HEIGHT_BISECT_LANE));
        assert!(hits.iter().any(|h| h.pr_number == 398));
        assert!(hits.iter().any(|h| h.pr_number == 399));
        assert!(hits.iter().any(|h| h.pr_number == 400));
    }
}
