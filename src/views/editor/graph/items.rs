//! Node card, header strip, port socket, and footer rendering on the blueprint canvas.

pub(super) struct NodeRenderCtx<'a> {
    pub(super) state: &'a crate::blueprint::GraphEditorState,
    pub(super) pointer: &'a super::surface::CanvasPointerState,
    pub(super) palette: crate::theme::KilnPalette,
    pub(super) node_severity: &'a std::collections::BTreeMap<
        rat_nodegraph::model::NodeId,
        crate::blueprint::DiagnosticSeverity,
    >,
}

struct CardRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    header_h: f32,
    badge_w: f32,
}

pub(super) fn draw_node_cards(frame: &mut iced::widget::canvas::Frame, ctx: &NodeRenderCtx<'_>) {
    for node in ctx.state.graph().nodes() {
        draw_single_node(frame, ctx, node);
    }
}

fn draw_single_node(
    frame: &mut iced::widget::canvas::Frame,
    ctx: &NodeRenderCtx<'_>,
    node: &rat_nodegraph::model::Node,
) {
    let p = ctx.palette;
    let meta = ctx.state.meta(node.id);
    let is_selected = ctx.state.selected_node() == Some(node.id);
    let is_hovered = ctx.pointer.hovered_node == Some(node.id);
    let diag_sev = ctx.node_severity.get(&node.id).copied();

    let (x, y) = ctx.state.world_to_screen(node.x as f32, node.y as f32);
    let w = crate::blueprint::NODE_CARD_WIDTH * ctx.state.zoom;
    let h = crate::blueprint::node_card_height(node) * ctx.state.zoom;
    let header_h = crate::blueprint::NODE_HEADER_HEIGHT * ctx.state.zoom;
    let badge_w = (42.0 * ctx.state.zoom).max(26.0);
    let rect = CardRect {
        x,
        y,
        w,
        h,
        header_h,
        badge_w,
    };

    let card_bg = if p.dark {
        crate::theme::hex(0x16181D)
    } else {
        p.secondary
    };
    let kind_accent = meta.map_or(p.primary, |m| super::style::kind_accent_color(m.kind, p));
    draw_card_frame(
        frame,
        &rect,
        p,
        (card_bg, kind_accent),
        (is_selected, is_hovered, diag_sev),
    );

    let card_muted_fg = if p.dark {
        crate::theme::hex(0xC2C8D4)
    } else {
        p.muted_foreground
    };

    if ctx.state.zoom >= 0.30 {
        draw_node_header_text(frame, ctx, node, &rect, kind_accent);
    }
    super::sockets::draw_node_ports(frame, ctx, node, (card_bg, card_muted_fg));
    if ctx.state.zoom >= 0.55 {
        draw_node_footer(frame, ctx, node, &rect, card_muted_fg);
    }
}

fn draw_card_frame(
    frame: &mut iced::widget::canvas::Frame,
    rect: &CardRect,
    p: crate::theme::KilnPalette,
    colors: (iced::Color, iced::Color),
    flags: (bool, bool, Option<crate::blueprint::DiagnosticSeverity>),
) {
    let (card_bg, kind_accent) = colors;
    let (is_selected, is_hovered, diag_sev) = flags;
    let shadow_off = if is_selected { 4.0 } else { 2.0 };
    frame.fill_rectangle(
        iced::Point::new(rect.x + shadow_off, rect.y + shadow_off),
        iced::Size::new(rect.w, rect.h),
        p.shadow_color,
    );
    frame.fill_rectangle(
        iced::Point::new(rect.x, rect.y),
        iced::Size::new(rect.w, rect.h),
        card_bg,
    );
    let header_bg = if p.dark {
        crate::theme::hex(0x20232B)
    } else {
        p.muted
    };
    frame.fill_rectangle(
        iced::Point::new(rect.x, rect.y),
        iced::Size::new(rect.w, rect.header_h),
        header_bg,
    );
    frame.fill_rectangle(
        iced::Point::new(rect.x, rect.y),
        iced::Size::new(rect.badge_w, rect.header_h),
        kind_accent,
    );
    let sep = iced::widget::canvas::Path::line(
        iced::Point::new(rect.x, rect.y + rect.header_h),
        iced::Point::new(rect.x + rect.w, rect.y + rect.header_h),
    );
    frame.stroke(&sep, crate::theme::solid_stroke(p.border, 1.0));

    let (border_color, border_w) = match (is_selected, diag_sev, is_hovered) {
        (true, _, _) => (crate::theme::BRAND_RED, 2.2),
        (false, Some(crate::blueprint::DiagnosticSeverity::Error), _) => (p.danger, 2.0),
        (false, Some(crate::blueprint::DiagnosticSeverity::Warning), _) => (p.warning, 1.5),
        (false, _, true) => (p.border_emphasis, 1.5),
        (false, _, false) => (p.frame, 1.0),
    };
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(
            iced::Point::new(rect.x, rect.y),
            iced::Size::new(rect.w, rect.h),
        ),
        crate::theme::solid_stroke(border_color, border_w),
    );
}

fn draw_node_header_text(
    frame: &mut iced::widget::canvas::Frame,
    ctx: &NodeRenderCtx<'_>,
    node: &rat_nodegraph::model::Node,
    rect: &CardRect,
    kind_accent: iced::Color,
) {
    let badge_text = ctx.state.meta(node.id).map_or("NOD", |m| m.kind.badge());
    frame.fill_text(crate::theme::aligned_canvas_text(
        crate::theme::canvas_text(
            badge_text.to_owned(),
            iced::Point::new(rect.x + rect.badge_w * 0.5, rect.y + rect.header_h * 0.5),
            crate::views::editor::contrasting_ink(kind_accent),
            iced::Pixels((10.0 * ctx.state.zoom).clamp(7.0, 14.0)),
            crate::views::FONT_MONO_BOLD,
        ),
        iced::alignment::Horizontal::Center,
        iced::alignment::Vertical::Center,
    ));

    let title_px = (11.0 * ctx.state.zoom).clamp(7.5, 16.0);
    let max_title_chars = ((rect.w - rect.badge_w - 14.0) / (title_px * 0.66)).max(4.0) as usize;
    frame.fill_text(crate::theme::aligned_canvas_text(
        crate::theme::canvas_text(
            super::style::clip_text(&node.label, max_title_chars),
            iced::Point::new(
                rect.x + rect.badge_w + 8.0 * ctx.state.zoom,
                rect.y + rect.header_h * 0.5,
            ),
            ctx.palette.foreground,
            iced::Pixels(title_px),
            crate::views::FONT_SANS_BOLD,
        ),
        iced::alignment::Horizontal::Left,
        iced::alignment::Vertical::Center,
    ));
}

fn draw_node_footer(
    frame: &mut iced::widget::canvas::Frame,
    ctx: &NodeRenderCtx<'_>,
    node: &rat_nodegraph::model::Node,
    rect: &CardRect,
    card_muted_fg: iced::Color,
) {
    let footer_y = rect.y + rect.h - 13.0 * ctx.state.zoom;
    let detail_str = ctx.state.meta(node.id).map_or("", |m| m.detail.as_str());
    let max_footer_chars = ((rect.w - 16.0) / (6.0 * ctx.state.zoom)).max(8.0) as usize;
    let is_empty = detail_str.trim().is_empty();
    let footer_line = if is_empty {
        "(missing spec/command)".to_owned()
    } else {
        super::style::clip_text(detail_str, max_footer_chars)
    };
    let footer_color = if is_empty {
        ctx.palette.danger
    } else {
        card_muted_fg
    };
    frame.fill_text(crate::theme::aligned_canvas_text(
        crate::theme::canvas_text(
            footer_line,
            iced::Point::new(rect.x + 8.0 * ctx.state.zoom, footer_y),
            footer_color,
            iced::Pixels((9.0 * ctx.state.zoom).clamp(7.0, 12.0)),
            crate::views::FONT_MONO,
        ),
        iced::alignment::Horizontal::Left,
        iced::alignment::Vertical::Center,
    ));
}
