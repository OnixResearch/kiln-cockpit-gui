//! Lane 1 rendering: Target Base, Active Batch (+ regen meter), and Next Batch Preview.

pub(super) struct BoxStyle {
    pub(super) palette: crate::theme::KilnPalette,
    pub(super) box_bg: iced::Color,
    pub(super) box_muted_fg: iced::Color,
}

pub(super) fn draw_base_box(
    frame: &mut iced::widget::canvas::Frame,
    mt: &crate::core::MergeTrainStatusView,
    style: &BoxStyle,
    base_w: f32,
) {
    let p = style.palette;
    let y = super::layout::CANVAS_PAD;
    let x = super::layout::CANVAS_PAD;
    super::shapes::draw_panel_box(
        frame,
        iced::Point::new(x, y),
        iced::Size::new(base_w, super::layout::LANE1_HEIGHT),
        style.box_bg,
        p.frame,
    );
    super::shapes::draw_header_strip(
        frame,
        &super::shapes::HeaderStripSpec {
            pos: iced::Point::new(x, y),
            width: base_w,
            title: "TARGET BASE",
            accent: None,
        },
        p,
    );
    let base_sha = mt.target_base_sha.as_deref().map_or_else(
        || "pending".to_owned(),
        |s| crate::core::abbreviate_id(s, 8),
    );
    let branch_text = format!("{} @ {base_sha}", mt.target_branch);
    let (state_note, state_color) = if mt.paused {
        ("TRAIN PAUSED", p.warning)
    } else if mt.bisect.is_some() {
        ("BISECTING CULPRIT", p.warning)
    } else if mt.active_batch_id.is_some() {
        ("SPECULATIVE CI LIVE", p.info)
    } else {
        ("IDLE · READY", p.success)
    };
    super::shapes::draw_mono_text(
        frame,
        &branch_text,
        iced::Point::new(x + 10.0, y + 44.0),
        (12.0, true),
        p.foreground,
    );
    super::shapes::draw_mono_text(
        frame,
        state_note,
        iced::Point::new(x + 10.0, y + 68.0),
        (10.0, true),
        state_color,
    );
    super::shapes::draw_mono_text(
        frame,
        "CAS FAST-FORWARD",
        iced::Point::new(x + 10.0, y + 92.0),
        (9.5, false),
        style.box_muted_fg,
    );
}

pub(super) fn draw_active_box(
    frame: &mut iced::widget::canvas::Frame,
    mt: &crate::core::MergeTrainStatusView,
    style: &BoxStyle,
    active_x: f32,
    active_w: f32,
) {
    let p = style.palette;
    let y = super::layout::CANVAS_PAD;
    let active_border = if mt.active_batch_is_bisect {
        p.warning
    } else if mt.active_batch_id.is_some() {
        p.info
    } else {
        p.border_emphasis
    };
    super::shapes::draw_panel_box(
        frame,
        iced::Point::new(active_x, y),
        iced::Size::new(active_w, super::layout::LANE1_HEIGHT),
        style.box_bg,
        active_border,
    );
    let active_title = match &mt.active_batch_id {
        Some(bid) if mt.active_batch_is_bisect => {
            format!("ACTIVE BISECT · {}", crate::core::abbreviate_id(bid, 12))
        }
        Some(bid) => format!("ACTIVE BATCH · {}", crate::core::abbreviate_id(bid, 12)),
        None => "ACTIVE BATCH · IDLE".to_owned(),
    };
    super::shapes::draw_header_strip(
        frame,
        &super::shapes::HeaderStripSpec {
            pos: iced::Point::new(active_x, y),
            width: active_w,
            title: &active_title,
            accent: mt.active_batch_id.as_ref().map(|_| active_border),
        },
        p,
    );
    if mt.active_batch_id.is_none() {
        super::shapes::draw_mono_text(
            frame,
            "No batch in flight.",
            iced::Point::new(active_x + 10.0, y + 48.0),
            (11.0, false),
            style.box_muted_fg,
        );
    }
    draw_regen_meter(frame, mt, style, active_x, active_w);
}

fn draw_regen_meter(
    frame: &mut iced::widget::canvas::Frame,
    mt: &crate::core::MergeTrainStatusView,
    style: &BoxStyle,
    active_x: f32,
    active_w: f32,
) {
    let p = style.palette;
    let max_iters = mt
        .policy
        .as_ref()
        .map(|pol| pol.max_conflict_iterations)
        .filter(|&n| n > 0)
        .unwrap_or(crate::core::DEFAULT_MERGE_TRAIN_MAX_CONFLICT_ITERS);
    let iters = mt
        .active_batch
        .as_ref()
        .map_or(0, |b| b.conflict_iterations);
    let meter_y = super::layout::CANVAS_PAD + super::layout::LANE1_HEIGHT - 24.0;
    let meter_color = if iters >= max_iters {
        p.danger
    } else if iters > 0 {
        p.warning
    } else {
        style.box_muted_fg
    };
    super::shapes::draw_mono_text(
        frame,
        &format!("MECH REGEN {iters}/{max_iters}"),
        iced::Point::new(active_x + 10.0, meter_y + 5.0),
        (9.5, true),
        meter_color,
    );
    let bar_pos = iced::Point::new(active_x + 112.0, meter_y);
    let bar_w = (active_w - 122.0).max(40.0);
    let bar_size = iced::Size::new(bar_w, 10.0);
    frame.fill_rectangle(bar_pos, bar_size, p.muted);
    let fill_ratio = if max_iters == 0 {
        0.0_f32
    } else if iters >= max_iters {
        1.0_f32
    } else {
        (f64::from(iters) / f64::from(max_iters)) as f32
    };
    if fill_ratio > 0.0 {
        let fill_color = if iters >= max_iters {
            p.danger
        } else {
            p.warning
        };
        frame.fill_rectangle(
            bar_pos,
            iced::Size::new(bar_w * fill_ratio, 10.0),
            fill_color,
        );
    }
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(bar_pos, bar_size),
        crate::theme::solid_stroke(p.border_emphasis, 1.0),
    );
}

pub(super) fn draw_preview_box(
    frame: &mut iced::widget::canvas::Frame,
    mt: &crate::core::MergeTrainStatusView,
    style: &BoxStyle,
    preview_x: f32,
    preview_w: f32,
) {
    let p = style.palette;
    let y = super::layout::CANVAS_PAD;
    let has_barrier = mt
        .next_batch_preview
        .as_ref()
        .is_some_and(|pv| pv.barrier_pr.is_some());
    let preview_border = if has_barrier {
        p.danger
    } else {
        p.border_emphasis
    };
    super::shapes::draw_panel_box(
        frame,
        iced::Point::new(preview_x, y),
        iced::Size::new(preview_w, super::layout::LANE1_HEIGHT),
        style.box_bg,
        preview_border,
    );
    let preview_header = match &mt.next_batch_preview {
        Some(pv) if pv.flush_ready => "NEXT BATCH PREVIEW · FLUSH READY".to_owned(),
        Some(pv) => format!(
            "NEXT BATCH PREVIEW · AUTO-FLUSH {}",
            crate::core::format_compact_duration_ms(pv.wait_remaining_ms)
        ),
        None => "NEXT BATCH PREVIEW · EMPTY".to_owned(),
    };
    super::shapes::draw_header_strip(
        frame,
        &super::shapes::HeaderStripSpec {
            pos: iced::Point::new(preview_x, y),
            width: preview_w,
            title: &preview_header,
            accent: has_barrier.then_some(p.danger),
        },
        p,
    );
    draw_preview_footer(frame, mt, style, preview_x);
}

fn draw_preview_footer(
    frame: &mut iced::widget::canvas::Frame,
    mt: &crate::core::MergeTrainStatusView,
    style: &BoxStyle,
    preview_x: f32,
) {
    let p = style.palette;
    let y = super::layout::CANVAS_PAD;
    let Some(preview) = &mt.next_batch_preview else {
        super::shapes::draw_mono_text(
            frame,
            "Queue has no pending PRs for next batch.",
            iced::Point::new(preview_x + 10.0, y + 52.0),
            (10.5, false),
            style.box_muted_fg,
        );
        return;
    };
    if let Some(first_skip) = preview.skipped_prs.first() {
        let overlap_pr = first_skip
            .overlapping_prs
            .first()
            .map_or_else(String::new, |n| format!(" vs #{n}"));
        let overlap_path = first_skip
            .overlapping_paths
            .first()
            .map_or_else(String::new, |path| {
                format!(" ({})", super::super::logic::clip_middle(path, 28))
            });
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
        let color = if first_skip.is_barrier {
            p.danger
        } else {
            p.warning
        };
        super::shapes::draw_mono_text(
            frame,
            &reason_line,
            iced::Point::new(preview_x + 10.0, y + 98.0),
            (9.5, first_skip.is_barrier),
            color,
        );
    } else if !preview.planned_prs.is_empty() {
        super::shapes::draw_mono_text(
            frame,
            "All planned PRs are path-disjoint (or mechanical-only).",
            iced::Point::new(preview_x + 10.0, y + 98.0),
            (9.5, false),
            style.box_muted_fg,
        );
    }
}
