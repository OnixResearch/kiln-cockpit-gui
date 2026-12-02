//! Grid, Bezier edge, live wiring preview, and HUD drawing routines.

pub(super) fn draw_blueprint_grid(
    frame: &mut iced::widget::canvas::Frame,
    size: iced::Size,
    state: &crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) {
    let pitch = super::style::GRID_PITCH_WORLD * state.zoom;
    if pitch < 10.0 {
        return;
    }
    let grid_color = if p.dark {
        crate::theme::hex_alpha(0xFFFFFF, 0.05)
    } else {
        crate::theme::hex_alpha(0x000000, 0.06)
    };
    let major_color = if p.dark {
        crate::theme::hex_alpha(0xFFFFFF, 0.11)
    } else {
        crate::theme::hex_alpha(0x000000, 0.12)
    };

    draw_vertical_grid_lines(
        frame,
        size,
        state.pan_x.rem_euclid(pitch),
        pitch,
        (grid_color, major_color),
    );
    draw_horizontal_grid_lines(
        frame,
        size,
        state.pan_y.rem_euclid(pitch),
        pitch,
        (grid_color, major_color),
    );
}

fn draw_vertical_grid_lines(
    frame: &mut iced::widget::canvas::Frame,
    size: iced::Size,
    start_x: f32,
    pitch: f32,
    colors: (iced::Color, iced::Color),
) {
    let mut gx = start_x;
    let mut step = 0i32;
    while gx < size.width {
        let color = if step % 4 == 0 { colors.1 } else { colors.0 };
        frame.stroke(
            &iced::widget::canvas::Path::line(
                iced::Point::new(gx, 0.0),
                iced::Point::new(gx, size.height),
            ),
            crate::theme::solid_stroke(color, 1.0),
        );
        gx += pitch;
        step += 1;
    }
}

fn draw_horizontal_grid_lines(
    frame: &mut iced::widget::canvas::Frame,
    size: iced::Size,
    start_y: f32,
    pitch: f32,
    colors: (iced::Color, iced::Color),
) {
    let mut gy = start_y;
    let mut step = 0i32;
    while gy < size.height {
        let color = if step % 4 == 0 { colors.1 } else { colors.0 };
        frame.stroke(
            &iced::widget::canvas::Path::line(
                iced::Point::new(0.0, gy),
                iced::Point::new(size.width, gy),
            ),
            crate::theme::solid_stroke(color, 1.0),
        );
        gy += pitch;
        step += 1;
    }
}

pub(super) fn draw_edges(
    frame: &mut iced::widget::canvas::Frame,
    state: &crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) {
    let selected_edge = state.selected_edge();
    for edge in state.graph().edges() {
        let Some(src_node_id) = state.graph().port_owner(edge.source) else {
            continue;
        };
        let Some(tgt_node_id) = state.graph().port_owner(edge.target) else {
            continue;
        };
        let (Some(src_node), Some(tgt_node)) = (
            state.graph().node(src_node_id),
            state.graph().node(tgt_node_id),
        ) else {
            continue;
        };
        let (Some((sx_w, sy_w)), Some((tx_w, ty_w))) = (
            crate::blueprint::port_world_position(src_node, edge.source),
            crate::blueprint::port_world_position(tgt_node, edge.target),
        ) else {
            continue;
        };

        let (sx, sy) = state.world_to_screen(sx_w, sy_w);
        let (tx, ty) = state.world_to_screen(tx_w, ty_w);
        let is_selected =
            selected_edge.is_some_and(|sel| sel.source == edge.source && sel.target == edge.target);
        let type_tag = state
            .graph()
            .port(edge.source)
            .map_or("dep", |port| port.type_tag.as_str());
        let edge_color = if is_selected {
            crate::theme::BRAND_RED
        } else {
            super::style::port_type_color(type_tag, p)
        };
        let stroke_w = if is_selected { 3.0 } else { 2.0 };
        draw_bezier_arrow(
            frame,
            iced::Point::new(sx, sy),
            iced::Point::new(tx, ty),
            edge_color,
            stroke_w,
        );
    }
}

pub(super) fn draw_wire_preview(
    frame: &mut iced::widget::canvas::Frame,
    state: &crate::blueprint::GraphEditorState,
    cursor_world: Option<(f32, f32)>,
) {
    if let Some(source_port_id) = state.wiring_source()
        && let Some(src_owner) = state.graph().port_owner(source_port_id)
        && let Some(src_node) = state.graph().node(src_owner)
        && let Some((sx_w, sy_w)) = crate::blueprint::port_world_position(src_node, source_port_id)
        && let Some((cx_w, cy_w)) = cursor_world
    {
        let (sx, sy) = state.world_to_screen(sx_w, sy_w);
        let (cx, cy) = state.world_to_screen(cx_w, cy_w);
        draw_bezier_arrow(
            frame,
            iced::Point::new(sx, sy),
            iced::Point::new(cx, cy),
            crate::theme::BRAND_RED,
            2.5,
        );
    }
}

pub(super) fn draw_bezier_arrow(
    frame: &mut iced::widget::canvas::Frame,
    from: iced::Point,
    to: iced::Point,
    color: iced::Color,
    width: f32,
) {
    let dx = (to.x - from.x).abs();
    let ctrl_offset = (dx * 0.45).clamp(36.0, 180.0);
    let cp1 = iced::Point::new(from.x + ctrl_offset, from.y);
    let cp2 = iced::Point::new(to.x - ctrl_offset, to.y);

    let curve = iced::widget::canvas::Path::new(|b| {
        b.move_to(from);
        b.bezier_curve_to(cp1, cp2, to);
    });
    frame.stroke(&curve, crate::theme::solid_stroke(color, width));

    let vx = to.x - cp2.x;
    let vy = to.y - cp2.y;
    let len = (vx * vx + vy * vy).sqrt();
    let (ux, uy) = if len > 0.001 {
        (vx / len, vy / len)
    } else {
        (1.0, 0.0)
    };
    let arrow_len = 9.0;
    let arrow_half_w = 4.2;
    let tip = iced::Point::new(to.x - ux * 5.0, to.y - uy * 5.0);
    let base = iced::Point::new(tip.x - ux * arrow_len, tip.y - uy * arrow_len);
    let px = -uy * arrow_half_w;
    let py = ux * arrow_half_w;
    let arrow = iced::widget::canvas::Path::new(|b| {
        b.move_to(tip);
        b.line_to(iced::Point::new(base.x + px, base.y + py));
        b.line_to(iced::Point::new(base.x - px, base.y - py));
        b.close();
    });
    frame.fill(&arrow, color);
}

pub(super) fn draw_hud_overlay(
    frame: &mut iced::widget::canvas::Frame,
    bounds: iced::Rectangle,
    state: &crate::blueprint::GraphEditorState,
    p: crate::theme::KilnPalette,
) {
    let hud_text = if state.wiring_source().is_some() {
        format!(
            "WIRING ACTIVE · CLICK COMPATIBLE INPUT PORT · RIGHT-CLICK TO CANCEL · ZOOM {:.0}%",
            state.zoom * 100.0
        )
    } else {
        format!(
            "{} · {} NODES · {} EDGES · ZOOM {:.0}% · DRAG NODE/CANVAS",
            state.domain.label(),
            state.graph().node_count(),
            state.graph().edge_count(),
            state.zoom * 100.0
        )
    };
    let hud_bg = if p.dark {
        crate::theme::hex_alpha(0x050505, 0.88)
    } else {
        crate::theme::hex_alpha(0xFFFFFF, 0.90)
    };
    let hud_rect_h = 22.0;
    let hud_rect_y = (bounds.height - hud_rect_h - 8.0).max(4.0);
    let hud_pos = iced::Point::new(8.0, hud_rect_y);
    let hud_size = iced::Size::new((bounds.width - 16.0).max(40.0), hud_rect_h);
    frame.fill_rectangle(hud_pos, hud_size, hud_bg);
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(hud_pos, hud_size),
        crate::theme::solid_stroke(p.border, 1.0),
    );
    let max_hud_chars = ((bounds.width - 32.0) / 6.4).floor().max(12.0) as usize;
    let hud_color = if state.wiring_source().is_some() {
        crate::theme::BRAND_RED
    } else {
        p.muted_foreground
    };
    frame.fill_text(crate::theme::aligned_canvas_text(
        crate::theme::canvas_text(
            super::style::clip_text(&hud_text, max_hud_chars),
            iced::Point::new(16.0, hud_rect_y + hud_rect_h * 0.5),
            hud_color,
            iced::Pixels(10.0),
            crate::views::FONT_MONO_BOLD,
        ),
        iced::alignment::Horizontal::Left,
        iced::alignment::Vertical::Center,
    ));
}
