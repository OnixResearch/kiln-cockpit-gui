//! Schematic entity tile drawing: frame, header bar, slot pips, and CPU/RAM micro-gauges.

const SLOT_PIP_CAP: u64 = 8;

pub(super) struct BlockFlags {
    pub(super) is_selected: bool,
    pub(super) is_hovered: bool,
}

struct BlockStyle {
    header_h: f32,
    accent: iced::Color,
    is_selected: bool,
    is_hovered: bool,
}

pub(super) fn draw_entity(
    frame: &mut iced::widget::canvas::Frame,
    p: crate::theme::KilnPalette,
    entity: &crate::core::factory::EntityBlock,
    cam: &crate::core::factory::ViewportCamera,
    flags: BlockFlags,
) {
    let tl = crate::core::factory::world_to_screen(
        cam,
        crate::core::factory::WorldPoint {
            x: entity.x,
            y: entity.y,
        },
    );
    let w = entity.w * cam.zoom;
    let h = entity.h * cam.zoom;
    let z = cam.zoom;
    let style = BlockStyle {
        header_h: 22.0 * z,
        accent: super::tone_color(p, entity.tone),
        is_selected: flags.is_selected,
        is_hovered: flags.is_hovered,
    };
    let rect = iced::Rectangle::new(iced::Point::new(tl.x, tl.y), iced::Size::new(w, h));
    draw_frame(frame, p, rect, &style);
    draw_labels(frame, p, entity, (rect, z), &style);
    draw_telemetry(frame, p, entity, tl, (w, h, style.header_h, z));
}

fn draw_frame(
    frame: &mut iced::widget::canvas::Frame,
    p: crate::theme::KilnPalette,
    rect: iced::Rectangle,
    style: &BlockStyle,
) {
    frame.fill_rectangle(rect.position(), rect.size(), p.secondary);
    frame.fill_rectangle(
        rect.position(),
        iced::Size::new(rect.width, style.header_h),
        if style.is_selected { p.foreground } else { p.muted },
    );
    frame.fill_rectangle(
        rect.position(),
        iced::Size::new((style.header_h * 0.18).max(2.0), rect.height),
        style.accent,
    );
    let border_color = if style.is_selected {
        crate::theme::BRAND_RED
    } else if style.is_hovered {
        p.foreground
    } else {
        p.frame
    };
    let border_w = if style.is_selected {
        2.0
    } else if style.is_hovered {
        1.5
    } else {
        1.0
    };
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(rect.position(), rect.size()),
        crate::theme::solid_stroke(border_color, border_w),
    );
}

fn draw_labels(
    frame: &mut iced::widget::canvas::Frame,
    p: crate::theme::KilnPalette,
    entity: &crate::core::factory::EntityBlock,
    geom: (iced::Rectangle, f32),
    style: &BlockStyle,
) {
    let (rect, z) = geom;
    let header_fg = if style.is_selected { p.background } else { p.foreground };
    frame.fill_text(crate::theme::canvas_text(
        format!("{} · {}", entity.code, entity.title),
        iced::Point::new(rect.x + 10.0 * z, rect.y + 4.0 * z),
        header_fg,
        iced::Pixels((11.0 * z).clamp(8.0, 15.0)),
        crate::views::FONT_MONO_BOLD,
    ));
    let mut badge_text = crate::theme::canvas_text(
        entity.badge.clone(),
        iced::Point::new(rect.x + rect.width - 8.0 * z, rect.y + 5.0 * z),
        if style.is_selected { p.background } else { style.accent },
        iced::Pixels((9.5 * z).clamp(7.5, 13.0)),
        crate::views::FONT_MONO_BOLD,
    );
    badge_text.horizontal_alignment = iced::alignment::Horizontal::Right;
    frame.fill_text(badge_text);
    frame.fill_text(crate::theme::canvas_text(
        entity.subtitle.clone(),
        iced::Point::new(rect.x + 10.0 * z, rect.y + style.header_h + 7.0 * z),
        p.muted_foreground,
        iced::Pixels((10.0 * z).clamp(7.5, 13.0)),
        crate::views::FONT_MONO,
    ));
}

fn draw_telemetry(
    frame: &mut iced::widget::canvas::Frame,
    p: crate::theme::KilnPalette,
    entity: &crate::core::factory::EntityBlock,
    tl: crate::core::factory::ScreenPoint,
    dims: (f32, f32, f32, f32),
) {
    let (w, h, header_h, z) = dims;
    if entity.slots_cap > 0 {
        draw_slot_pips(frame, p, entity, (tl.x + 10.0 * z, tl.y + header_h + 24.0 * z, z));
    }
    if let (Some(cpu), Some(mem)) = (entity.cpu_pct, entity.mem_pct) {
        let bar_y = tl.y + h - 22.0 * z;
        let half_w = (w - 28.0 * z) * 0.5;
        draw_micro_gauge(
            frame,
            p,
            "CPU",
            cpu,
            iced::Rectangle::new(iced::Point::new(tl.x + 10.0 * z, bar_y), iced::Size::new(half_w, z)),
        );
        draw_micro_gauge(
            frame,
            p,
            "RAM",
            mem,
            iced::Rectangle::new(
                iced::Point::new(tl.x + 18.0 * z + half_w, bar_y),
                iced::Size::new(half_w, z),
            ),
        );
    } else if let Some(rev) = &entity.rev_short {
        frame.fill_text(crate::theme::canvas_text(
            rev.clone(),
            iced::Point::new(tl.x + 10.0 * z, tl.y + h - 18.0 * z),
            p.muted_foreground,
            iced::Pixels((9.0 * z).clamp(7.0, 12.0)),
            crate::views::FONT_MONO,
        ));
    }
}

fn draw_slot_pips(
    frame: &mut iced::widget::canvas::Frame,
    p: crate::theme::KilnPalette,
    entity: &crate::core::factory::EntityBlock,
    origin: (f32, f32, f32),
) {
    let (x0, y, z) = origin;
    let shown = entity.slots_cap.min(SLOT_PIP_CAP);
    let busy = entity.slots_cap.saturating_sub(entity.slots_free);
    let pip_sz = (8.0 * z).clamp(4.0, 11.0);
    let gap = (3.0 * z).max(2.0);
    for idx in 0..shown {
        let idx_f = u16::try_from(idx).map_or(0.0, f32::from);
        let x = x0 + idx_f * (pip_sz + gap);
        let is_busy = idx < busy;
        frame.fill_rectangle(
            iced::Point::new(x, y),
            iced::Size::new(pip_sz, pip_sz),
            if is_busy { p.foreground } else { p.muted },
        );
        frame.stroke(
            &iced::widget::canvas::Path::rectangle(
                iced::Point::new(x, y),
                iced::Size::new(pip_sz, pip_sz),
            ),
            crate::theme::solid_stroke(if is_busy { p.foreground } else { p.success }, 1.0),
        );
    }
}

fn draw_micro_gauge(
    frame: &mut iced::widget::canvas::Frame,
    p: crate::theme::KilnPalette,
    label: &str,
    pct: f32,
    rect: iced::Rectangle,
) {
    let (x, y, w, z) = (rect.x, rect.y, rect.width, rect.height);
    let clamped = pct.clamp(0.0, 100.0);
    let fill = if clamped >= 90.0 {
        p.danger
    } else if clamped >= 75.0 {
        p.warning
    } else {
        p.foreground
    };
    frame.fill_text(crate::theme::canvas_text(
        format!("{label} {clamped:.0}%"),
        iced::Point::new(x, y - 12.0 * z),
        fill,
        iced::Pixels((9.0 * z).clamp(7.0, 12.0)),
        crate::views::FONT_MONO_BOLD,
    ));
    let bar_h = (6.0 * z).clamp(4.0, 9.0);
    frame.fill_rectangle(iced::Point::new(x, y), iced::Size::new(w, bar_h), p.muted);
    frame.fill_rectangle(
        iced::Point::new(x, y),
        iced::Size::new((w * clamped / 100.0).max(2.0), bar_h),
        fill,
    );
    frame.stroke(
        &iced::widget::canvas::Path::rectangle(iced::Point::new(x, y), iced::Size::new(w, bar_h)),
        crate::theme::solid_stroke(p.border, 1.0),
    );
}
