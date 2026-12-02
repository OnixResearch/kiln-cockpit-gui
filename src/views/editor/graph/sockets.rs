//! Port socket circle and typed label rendering for blueprint nodes.

pub(super) fn draw_node_ports(
    frame: &mut iced::widget::canvas::Frame,
    ctx: &super::items::NodeRenderCtx<'_>,
    node: &rat_nodegraph::model::Node,
    colors: (iced::Color, iced::Color),
) {
    let wiring_source = ctx.state.wiring_source();
    let wiring_source_tag = wiring_source
        .and_then(|pid| ctx.state.graph().port(pid))
        .map(|port| port.type_tag.as_str());
    let socket_r = (super::style::PORT_SOCKET_RADIUS * ctx.state.zoom).clamp(3.0, 9.0);

    for port in node.input_ports.iter().chain(node.output_ports.iter()) {
        let Some((px_w, py_w)) = crate::blueprint::port_world_position(node, port.id) else {
            continue;
        };
        let (px, py) = ctx.state.world_to_screen(px_w, py_w);
        draw_single_port(
            frame,
            ctx,
            port,
            (px, py, socket_r),
            (colors, wiring_source, wiring_source_tag),
        );
    }
}

fn draw_single_port(
    frame: &mut iced::widget::canvas::Frame,
    ctx: &super::items::NodeRenderCtx<'_>,
    port: &rat_nodegraph::model::Port,
    geom: (f32, f32, f32),
    meta: (
        (iced::Color, iced::Color),
        Option<rat_nodegraph::model::PortId>,
        Option<&str>,
    ),
) {
    let (px, py, socket_r) = geom;
    let ((card_bg, card_muted_fg), wiring_source, wiring_source_tag) = meta;
    let is_port_hovered = ctx.pointer.hovered_port == Some(port.id);
    let is_wiring_src = wiring_source == Some(port.id);
    let is_compat_target = wiring_source_tag.is_some_and(|src_tag| {
        port.direction == rat_nodegraph::model::PortDirection::Input
            && src_tag == port.type_tag
            && ctx.state.graph().port_owner(port.id)
                != wiring_source.and_then(|s| ctx.state.graph().port_owner(s))
    });

    let p_color = super::style::port_type_color(&port.type_tag, ctx.palette);
    let draw_r = if is_port_hovered || is_wiring_src || is_compat_target {
        socket_r * 1.35
    } else {
        socket_r
    };
    let circle = iced::widget::canvas::Path::circle(iced::Point::new(px, py), draw_r);
    let fill_color = if is_wiring_src {
        crate::theme::BRAND_RED
    } else {
        p_color
    };
    let stroke_color = if is_compat_target || is_port_hovered {
        ctx.palette.foreground
    } else {
        card_bg
    };
    let stroke_w = if is_compat_target { 2.0 } else { 1.2 };
    frame.fill(&circle, fill_color);
    frame.stroke(&circle, crate::theme::solid_stroke(stroke_color, stroke_w));

    if ctx.state.zoom >= 0.6 {
        draw_port_label(frame, port, (px, py, draw_r), ctx.state.zoom, card_muted_fg);
    }
}

fn draw_port_label(
    frame: &mut iced::widget::canvas::Frame,
    port: &rat_nodegraph::model::Port,
    geom: (f32, f32, f32),
    zoom: f32,
    card_muted_fg: iced::Color,
) {
    let (px, py, draw_r) = geom;
    let (tx, align) = match port.direction {
        rat_nodegraph::model::PortDirection::Input => {
            (px + draw_r + 5.0, iced::alignment::Horizontal::Left)
        }
        rat_nodegraph::model::PortDirection::Output => {
            (px - draw_r - 5.0, iced::alignment::Horizontal::Right)
        }
    };
    frame.fill_text(crate::theme::aligned_canvas_text(
        crate::theme::canvas_text(
            format!(
                "{}:{}",
                port.label,
                super::style::short_type_tag(&port.type_tag)
            ),
            iced::Point::new(tx, py),
            card_muted_fg,
            iced::Pixels((9.5 * zoom).clamp(7.0, 13.0)),
            crate::views::FONT_MONO,
        ),
        align,
        iced::alignment::Vertical::Center,
    ));
}
