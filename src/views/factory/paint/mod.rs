//! NASA-1975 drafting grid, Manhattan conduits, live bus packets, and hover tooltips.

mod tile;

const GRID_STEP_WORLD: f32 = 24.0;

pub(super) struct RenderContext<'a> {
    pub(super) palette: crate::theme::KilnPalette,
    pub(super) scene: &'a crate::core::factory::FloorScene,
    pub(super) camera: &'a crate::core::factory::ViewportCamera,
}

pub(super) struct DynamicOverlay<'a> {
    pub(super) phase_secs: f32,
    pub(super) hovered: Option<&'a crate::core::factory::EntityId>,
    pub(super) cursor_local: Option<iced::Point>,
}

#[must_use]
pub(super) fn tone_color(
    p: crate::theme::KilnPalette,
    tone: crate::core::factory::EntityTone,
) -> iced::Color {
    match tone {
        crate::core::factory::EntityTone::Nominal => p.success,
        crate::core::factory::EntityTone::Active => p.info,
        crate::core::factory::EntityTone::Warning => p.warning,
        crate::core::factory::EntityTone::Danger => p.danger,
        crate::core::factory::EntityTone::Paused => p.muted_foreground,
    }
}

pub(super) fn draw_static_floor(
    frame: &mut iced::widget::canvas::Frame,
    bounds: iced::Rectangle,
    ctx: &RenderContext<'_>,
    selected: Option<&crate::core::factory::EntityId>,
    hovered: Option<&crate::core::factory::EntityId>,
) {
    let size = bounds.size();
    frame.fill_rectangle(iced::Point::ORIGIN, size, ctx.palette.background);
    draw_drafting_grid(frame, size, ctx.palette, ctx.camera);
    for edge in &ctx.scene.conduits {
        draw_conduit_trace(frame, ctx.palette, edge, ctx.camera);
    }
    for entity in &ctx.scene.entities {
        let flags = tile::BlockFlags {
            is_selected: selected.is_some_and(|s| s == &entity.id),
            is_hovered: hovered.is_some_and(|h| h == &entity.id),
        };
        tile::draw_entity(frame, ctx.palette, entity, ctx.camera, flags);
    }
}

pub(super) fn draw_dynamic_floor(
    frame: &mut iced::widget::canvas::Frame,
    bounds: iced::Rectangle,
    ctx: &RenderContext<'_>,
    overlay: &DynamicOverlay<'_>,
) {
    let pulse_alpha = 0.35 + 0.55 * (overlay.phase_secs * 4.2).sin().abs();
    draw_bus_packets(frame, ctx, overlay.phase_secs);
    draw_alert_rings(frame, ctx, pulse_alpha);
    if let (Some(hid), Some(cur)) = (overlay.hovered, overlay.cursor_local)
        && let Some(entity) = ctx.scene.entities.iter().find(|e| &e.id == hid)
    {
        draw_hover_tooltip(frame, bounds.size(), ctx.palette, entity, cur);
    }
}

fn draw_bus_packets(
    frame: &mut iced::widget::canvas::Frame,
    ctx: &RenderContext<'_>,
    phase_secs: f32,
) {
    for edge in &ctx.scene.conduits {
        for pkt in crate::core::factory::sample_conduit_packets(edge, phase_secs) {
            let sp = crate::core::factory::world_to_screen(
                ctx.camera,
                crate::core::factory::WorldPoint { x: pkt.x, y: pkt.y },
            );
            let r = (3.5 * ctx.camera.zoom).clamp(2.5, 5.5);
            let color = match pkt.tone {
                crate::core::factory::EntityTone::Danger => crate::theme::BRAND_RED,
                crate::core::factory::EntityTone::Warning => ctx.palette.warning,
                _ => ctx.palette.foreground,
            };
            frame.fill_rectangle(
                iced::Point::new(sp.x - r, sp.y - r),
                iced::Size::new(r * 2.0, r * 2.0),
                color,
            );
        }
    }
}

fn draw_alert_rings(
    frame: &mut iced::widget::canvas::Frame,
    ctx: &RenderContext<'_>,
    pulse_alpha: f32,
) {
    for entity in &ctx.scene.entities {
        if !entity.pulse_alert {
            continue;
        }
        let tl = crate::core::factory::world_to_screen(
            ctx.camera,
            crate::core::factory::WorldPoint {
                x: entity.x,
                y: entity.y,
            },
        );
        let w = entity.w * ctx.camera.zoom;
        let h = entity.h * ctx.camera.zoom;
        let mut ring = match entity.tone {
            crate::core::factory::EntityTone::Danger => crate::theme::BRAND_RED,
            crate::core::factory::EntityTone::Warning
            | crate::core::factory::EntityTone::Paused => ctx.palette.warning,
            _ => ctx.palette.info,
        };
        ring.a = pulse_alpha;
        frame.stroke(
            &iced::widget::canvas::Path::rectangle(
                iced::Point::new(tl.x - 2.0, tl.y - 2.0),
                iced::Size::new(w + 4.0, h + 4.0),
            ),
            crate::theme::solid_stroke(ring, 2.0),
        );
    }
}

fn draw_drafting_grid(
    frame: &mut iced::widget::canvas::Frame,
    size: iced::Size,
    p: crate::theme::KilnPalette,
    cam: &crate::core::factory::ViewportCamera,
) {
    let step = (GRID_STEP_WORLD * cam.zoom).max(12.0);
    let mut dot_color = p.border_emphasis;
    dot_color.a = 0.35;
    let ox = cam.pan_x.rem_euclid(step);
    let oy = cam.pan_y.rem_euclid(step);
    let mut y = oy;
    let mut row_guard = 0u16;
    while y <= size.height && row_guard < 110 {
        let mut x = ox;
        let mut col_guard = 0u16;
        while x <= size.width && col_guard < 150 {
            frame.fill_rectangle(
                iced::Point::new(x, y),
                iced::Size::new(1.5, 1.5),
                dot_color,
            );
            x += step;
            col_guard = col_guard.saturating_add(1);
        }
        y += step;
        row_guard = row_guard.saturating_add(1);
    }
}

fn draw_conduit_trace(
    frame: &mut iced::widget::canvas::Frame,
    p: crate::theme::KilnPalette,
    edge: &crate::core::factory::ConduitEdge,
    cam: &crate::core::factory::ViewportCamera,
) {
    let Some(first) = edge.waypoints.first() else {
        return;
    };
    let path = iced::widget::canvas::Path::new(|b| {
        let s0 = crate::core::factory::world_to_screen(
            cam,
            crate::core::factory::WorldPoint {
                x: first.0,
                y: first.1,
            },
        );
        b.move_to(iced::Point::new(s0.x, s0.y));
        for pt in edge.waypoints.iter().skip(1) {
            let sp = crate::core::factory::world_to_screen(
                cam,
                crate::core::factory::WorldPoint { x: pt.0, y: pt.1 },
            );
            b.line_to(iced::Point::new(sp.x, sp.y));
        }
    });
    let mut color = match edge.tone {
        crate::core::factory::EntityTone::Danger => p.danger,
        crate::core::factory::EntityTone::Warning => p.warning,
        _ if edge.flow_rate > 0.01 => p.frame,
        _ => p.border_emphasis,
    };
    color.a = if edge.flow_rate > 0.01 { 0.8 } else { 0.45 };
    frame.stroke(
        &path,
        crate::theme::solid_stroke(color, (1.5 * cam.zoom).clamp(1.0, 2.5)),
    );
}

fn draw_hover_tooltip(
    frame: &mut iced::widget::canvas::Frame,
    size: iced::Size,
    p: crate::theme::KilnPalette,
    entity: &crate::core::factory::EntityBlock,
    cursor: iced::Point,
) {
    let tip_w = 228.0_f32;
    let tip_h = 66.0_f32;
    let x = (cursor.x + 14.0).min((size.width - tip_w - 12.0).max(8.0));
    let y = (cursor.y + 14.0).min((size.height - tip_h - 56.0).max(40.0));
    frame.fill_rectangle(
        iced::Point::new(x, y),
        iced::Size::new(tip_w, tip_h),
        crate::theme::SIDEBAR_BG,
    );
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(
            iced::Point::new(x, y),
            iced::Size::new(tip_w, tip_h),
        ),
        crate::theme::solid_stroke(tone_color(p, entity.tone), 1.5),
    );
    frame.fill_text(crate::theme::canvas_text(
        format!("{} [{}]", entity.title, entity.badge),
        iced::Point::new(x + 8.0, y + 7.0),
        crate::theme::SIDEBAR_FG,
        iced::Pixels(10.5),
        crate::views::FONT_MONO_BOLD,
    ));
    frame.fill_text(crate::theme::canvas_text(
        entity.subtitle.clone(),
        iced::Point::new(x + 8.0, y + 25.0),
        crate::theme::SIDEBAR_MUTED,
        iced::Pixels(9.5),
        crate::views::FONT_MONO,
    ));
    let hint = match &entity.rev_short {
        Some(rev) => format!("REV {rev} · CLICK TO INSPECT"),
        None => "CLICK TO OPEN TACTICAL INSPECTOR".to_owned(),
    };
    frame.fill_text(crate::theme::canvas_text(
        hint,
        iced::Point::new(x + 8.0, y + 44.0),
        crate::theme::BRAND_RED,
        iced::Pixels(9.0),
        crate::views::FONT_MONO,
    ));
}
