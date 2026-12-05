//! HiDPI 1.25x canvas clipping verification under real tiny-skia rendering.

#[test]
fn hidpi_visual_editor_and_merge_queue_canvas_clipping_under_real_tiny_skia() -> Result<(), String>
{
    for (tab, label) in [
        (crate::core::CockpitTab::Editor, "editor"),
        (crate::core::CockpitTab::MergeQueue, "merge-queue"),
    ] {
        let mut app = super::super::seed::build_populated_app(tab)?;
        app.dark_mode = false;
        let pixmap = render_hidpi_pixmap(&app, (1532.0, 966.0), 1.25)?;
        if let Ok(dir) = std::env::var("KILN_GUI_HIDPI_PNG_DIR") {
            let out_path = std::path::PathBuf::from(dir).join(format!("hidpi-125x-{label}.png"));
            save_bgra_pixmap_png(&pixmap, &out_path)?;
        }
        if tab == crate::core::CockpitTab::Editor {
            app.graph_editor.pan_x += 40.0;
            app.graph_editor.pan_y -= 280.0;
            let shifted_pixmap = render_hidpi_pixmap(&app, (1532.0, 966.0), 1.25)?;
            verify_editor_canvas_clipping(&pixmap, &shifted_pixmap)?;
        }
    }
    Ok(())
}

pub(super) fn render_hidpi_pixmap(
    app: &crate::shell::CockpitApp,
    logical_size: (f32, f32),
    scale: f32,
) -> Result<tiny_skia::Pixmap, String> {
    let (logical_w, logical_h) = logical_size;
    let phys_w = (logical_w * scale).round() as u32;
    let phys_h = (logical_h * scale).round() as u32;
    let vp = iced::Size::new(logical_w, logical_h);
    let mut renderer = super::super::engine::ink::new_test_renderer();
    let theme = app.theme();
    let element = app.view();
    let mut tree = iced::advanced::widget::Tree::new(&element);
    let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, vp);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = iced::advanced::layout::Layout::new(&node);
    let style = iced::advanced::renderer::Style {
        text_color: iced::Color::BLACK,
    };
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &theme,
        &style,
        layout,
        iced::mouse::Cursor::Unavailable,
        &iced::Rectangle::new(iced::Point::ORIGIN, vp),
    );
    let Some(skia) = super::super::engine::ink::tiny_skia_renderer_mut(&mut renderer) else {
        return Err("expected tiny-skia secondary renderer".to_owned());
    };
    let mut pixmap = tiny_skia::Pixmap::new(phys_w, phys_h)
        .ok_or_else(|| "failed to allocate tiny-skia pixmap".to_owned())?;
    let mut clip_mask = tiny_skia::Mask::new(phys_w, phys_h)
        .ok_or_else(|| "failed to allocate tiny-skia clip mask".to_owned())?;
    let mut pixels = pixmap.as_mut();
    let viewport = iced_tiny_skia::graphics::Viewport::with_physical_size(
        iced::Size::new(phys_w, phys_h),
        f64::from(scale),
    );
    let bg = crate::theme::KilnPalette::for_mode(app.dark_mode).background;
    skia.draw::<&str>(
        &mut pixels,
        &mut clip_mask,
        &viewport,
        &[iced::Rectangle::new(iced::Point::ORIGIN, vp)],
        bg,
        &[],
    );
    Ok(pixmap)
}

pub(super) fn save_bgra_pixmap_png(
    pixmap: &tiny_skia::Pixmap,
    out_path: &std::path::Path,
) -> Result<(), String> {
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    let Some(mut rgba_pm) = tiny_skia::Pixmap::new(pixmap.width(), pixmap.height()) else {
        return Err("failed to allocate rgba pixmap".to_owned());
    };
    for (s, d) in pixmap
        .data()
        .chunks_exact(4)
        .zip(rgba_pm.data_mut().chunks_exact_mut(4))
    {
        if let ([b, g, r, a], [dr, dg, db, da]) = (s, d) {
            *dr = *r;
            *dg = *g;
            *db = *b;
            *da = *a;
        }
    }
    rgba_pm
        .save_png(out_path)
        .map_err(|e| format!("failed to save {}: {e}", out_path.display()))
}

fn verify_editor_canvas_clipping(
    pixmap: &tiny_skia::Pixmap,
    shifted_pixmap: &tiny_skia::Pixmap,
) -> Result<(), String> {
    let phys_w = pixmap.width();
    let phys_h = pixmap.height();
    let data = pixmap.data();
    let shifted = shifted_pixmap.data();
    let expected = kiln_ui_core::identity::LIGHT_PALETTE.muted;
    let mut leaked_toolbar = 0usize;
    let mut leaked_inspector = 0usize;
    let mut bottom_right_canvas_hits = 0usize;
    for y in 0..phys_h {
        for x in 0..phys_w {
            let Ok(idx) = usize::try_from((y * phys_w + x) * 4) else {
                continue;
            };
            let c0 = data.get(idx).copied().unwrap_or(0);
            let c1 = data.get(idx + 1).copied().unwrap_or(0);
            let c2 = data.get(idx + 2).copied().unwrap_or(0);
            let s0 = shifted.get(idx).copied().unwrap_or(0);
            let s1 = shifted.get(idx + 1).copied().unwrap_or(0);
            let s2 = shifted.get(idx + 2).copied().unwrap_or(0);
            if c0 != s0 || c1 != s1 || c2 != s2 {
                if y < 340 {
                    leaked_toolbar += 1;
                }
                if x >= 1520 {
                    leaked_inspector += 1;
                }
            }
            let is_canvas_bg = (c0 == expected.r && c1 == expected.g && c2 == expected.b)
                || (c0 == expected.b && c1 == expected.g && c2 == expected.r);
            if is_canvas_bg && (1160..1420).contains(&x) && (800..960).contains(&y) {
                bottom_right_canvas_hits += 1;
            }
        }
    }
    if leaked_toolbar > 0 {
        return Err(format!(
            "Editor canvas leaked {leaked_toolbar} pixels up into toolbar when panned at 1.25x HiDPI"
        ));
    }
    if leaked_inspector > 0 {
        return Err(format!(
            "Editor canvas leaked {leaked_inspector} pixels right into inspector when panned at 1.25x HiDPI"
        ));
    }
    if bottom_right_canvas_hits < 1000 {
        return Err(format!(
            "Editor canvas_bg failed to fill lower-right canvas quadrant at 1.25x HiDPI (hits={bottom_right_canvas_hits})"
        ));
    }
    Ok(())
}
