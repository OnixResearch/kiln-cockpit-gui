//! Lane 2 bisect tree boxes and clickable PR chip overlays on the speculative train canvas.

const LANE2_HEIGHT: f32 = 86.0;

pub(super) fn draw_bisect_lane(
    frame: &mut iced::widget::canvas::Frame,
    bisect: &crate::core::MergeTrainBisectView,
    style: &super::primary::BoxStyle,
    bounds_w: f32,
    arrow_w: f32,
) {
    let p = style.palette;
    let lane2_y = super::layout::CANVAS_PAD + super::layout::LANE1_HEIGHT + 12.0;
    let (root_w, phase_w, deferred_w) =
        super::layout::lane2_widths(bounds_w, arrow_w, !bisect.deferred.is_empty());
    let phase_x = super::layout::CANVAS_PAD + root_w + arrow_w;

    draw_bisect_root_box(frame, bisect, style, lane2_y, root_w);
    super::shapes::draw_arrow(
        frame,
        super::layout::CANVAS_PAD + root_w + 3.0,
        phase_x - 3.0,
        lane2_y + LANE2_HEIGHT * 0.5,
        p.warning,
    );
    draw_bisect_phase_box(frame, bisect, style, (phase_x, lane2_y), phase_w);

    if deferred_w > 0.0 {
        let def_x = phase_x + phase_w + arrow_w;
        super::shapes::draw_arrow(
            frame,
            phase_x + phase_w + 3.0,
            def_x - 3.0,
            lane2_y + LANE2_HEIGHT * 0.5,
            p.border_emphasis,
        );
        super::shapes::draw_panel_box(
            frame,
            iced::Point::new(def_x, lane2_y),
            iced::Size::new(deferred_w, LANE2_HEIGHT),
            style.box_bg,
            p.border_emphasis,
        );
        let def_title = format!("DEFERRED TAIL ({})", bisect.deferred.len());
        super::shapes::draw_header_strip(
            frame,
            &super::shapes::HeaderStripSpec {
                pos: iced::Point::new(def_x, lane2_y),
                width: deferred_w,
                title: &def_title,
                accent: None,
            },
            p,
        );
    }
}

fn draw_bisect_root_box(
    frame: &mut iced::widget::canvas::Frame,
    bisect: &crate::core::MergeTrainBisectView,
    style: &super::primary::BoxStyle,
    lane2_y: f32,
    root_w: f32,
) {
    let p = style.palette;
    let x = super::layout::CANVAS_PAD;
    super::shapes::draw_panel_box(
        frame,
        iced::Point::new(x, lane2_y),
        iced::Size::new(root_w, LANE2_HEIGHT),
        style.box_bg,
        p.warning,
    );
    super::shapes::draw_header_strip(
        frame,
        &super::shapes::HeaderStripSpec {
            pos: iced::Point::new(x, lane2_y),
            width: root_w,
            title: "BISECT ROOT",
            accent: Some(p.warning),
        },
        p,
    );
    let root_id = crate::core::abbreviate_id(&bisect.root_batch_id, 14);
    super::shapes::draw_mono_text(
        frame,
        &root_id,
        iced::Point::new(x + 10.0, lane2_y + 42.0),
        (11.0, true),
        p.foreground,
    );
    let base_text = format!("base {}", crate::core::abbreviate_id(&bisect.base_sha, 8));
    super::shapes::draw_mono_text(
        frame,
        &base_text,
        iced::Point::new(x + 10.0, lane2_y + 62.0),
        (9.5, false),
        style.box_muted_fg,
    );
}

fn draw_bisect_phase_box(
    frame: &mut iced::widget::canvas::Frame,
    bisect: &crate::core::MergeTrainBisectView,
    style: &super::primary::BoxStyle,
    origin: (f32, f32),
    phase_w: f32,
) {
    let (phase_x, lane2_y) = origin;
    let p = style.palette;
    super::shapes::draw_panel_box(
        frame,
        iced::Point::new(phase_x, lane2_y),
        iced::Size::new(phase_w, LANE2_HEIGHT),
        style.box_bg,
        p.warning,
    );
    let (phase_header, phase_footer) = format_bisect_phase_copy(&bisect.phase);
    super::shapes::draw_header_strip(
        frame,
        &super::shapes::HeaderStripSpec {
            pos: iced::Point::new(phase_x, lane2_y),
            width: phase_w,
            title: &phase_header,
            accent: Some(p.warning),
        },
        p,
    );
    super::shapes::draw_mono_text(
        frame,
        &phase_footer,
        iced::Point::new(phase_x + 10.0, lane2_y + 68.0),
        (9.5, false),
        style.box_muted_fg,
    );
}

fn format_bisect_phase_copy(phase: &crate::core::MergeTrainBisectPhaseView) -> (String, String) {
    match phase {
        crate::core::MergeTrainBisectPhaseView::ProbingLeft { left, right } => (
            format!(
                "BISECT · PROBING LEFT ({}) | RIGHT HELD ({})",
                left.len(),
                right.len()
            ),
            "Binary split: probing left half first; right half waits".to_owned(),
        ),
        crate::core::MergeTrainBisectPhaseView::ProbingRight { right } => (
            format!("BISECT · PROBING RIGHT ({})", right.len()),
            "Left half landed cleanly; isolating culprit in right half".to_owned(),
        ),
        crate::core::MergeTrainBisectPhaseView::PairProbeFirst { first, second } => (
            "PAIR PROBE 1/2 · TESTING FIRST SOLO".to_owned(),
            format!(
                "Testing #{} solo on base; #{} held pending verdict",
                first.pr_number, second.pr_number
            ),
        ),
        crate::core::MergeTrainBisectPhaseView::PairProbeSecond {
            first,
            first_landed_sha,
            second,
            ..
        } => (
            format!(
                "PAIR PROBE 2/2 · 1ST PASS ({}) HELD PENDING 2ND",
                crate::core::abbreviate_id(first_landed_sha, 6)
            ),
            format!(
                "#{} passed -> {} (held); testing #{} to detect interacting pair",
                first.pr_number,
                crate::core::abbreviate_id(first_landed_sha, 8),
                second.pr_number
            ),
        ),
        crate::core::MergeTrainBisectPhaseView::Unknown { label } => (
            format!("BISECT · {}", label.to_uppercase()),
            "Active culprit isolation".to_owned(),
        ),
    }
}

pub(super) fn draw_pr_chips(
    frame: &mut iced::widget::canvas::Frame,
    hits: &[super::layout::PrChipHitbox],
    p: crate::theme::KilnPalette,
    selection: (Option<u64>, Option<u64>),
    overlapping_with_selected: &std::collections::BTreeSet<u64>,
) {
    let (selected_pr, hovered_pr) = selection;
    for hit in hits {
        let (fg, bg) = p.signal(hit.tone);
        let is_selected = selected_pr == Some(hit.pr_number);
        let is_hovered = hovered_pr == Some(hit.pr_number);
        let is_overlapping = overlapping_with_selected.contains(&hit.pr_number);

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
            &iced::widget::canvas::Path::rectangle(hit.rect.position(), hit.rect.size()),
            crate::theme::solid_stroke(stroke_color, stroke_w),
        );
        frame.fill_text(crate::theme::aligned_canvas_text(
            crate::theme::canvas_text(
                hit.label.clone(),
                iced::Point::new(hit.rect.center_x(), hit.rect.center_y()),
                fg,
                iced::Pixels(10.0),
                crate::views::FONT_MONO_BOLD,
            ),
            iced::alignment::Horizontal::Center,
            iced::alignment::Vertical::Center,
        ));
    }
}
