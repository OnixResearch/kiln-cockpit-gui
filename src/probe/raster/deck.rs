//! Offscreen app rendering via real `iced_tiny_skia::Renderer::draw` into `RgbaCanvas` PNGs.

struct WorkspaceScrollSnap {
    rel_y: f32,
    is_snapped: bool,
}

impl iced::advanced::widget::Operation<()> for WorkspaceScrollSnap {
    fn container(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        _bounds: iced::Rectangle,
        operate_on_children: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<()>),
    ) {
        operate_on_children(self);
    }

    fn scrollable(
        &mut self,
        state: &mut dyn iced::advanced::widget::operation::Scrollable,
        _id: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        _translation: iced::Vector,
    ) {
        if !self.is_snapped && bounds.x >= 200.0 && content_bounds.height > bounds.height + 1.0 {
            state.snap_to(iced::widget::scrollable::RelativeOffset {
                x: 0.0,
                y: self.rel_y,
            });
            self.is_snapped = true;
        }
    }

    fn focusable(
        &mut self,
        _state: &mut dyn iced::advanced::widget::operation::Focusable,
        _id: Option<&iced::advanced::widget::Id>,
    ) {
    }

    fn text_input(
        &mut self,
        _state: &mut dyn iced::advanced::widget::operation::TextInput,
        _id: Option<&iced::advanced::widget::Id>,
    ) {
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<()> {
        iced::advanced::widget::operation::Outcome::None
    }
}

pub(crate) fn render_app_to_png(
    app: &crate::shell::CockpitApp,
    viewport: iced::Size,
    path: &std::path::Path,
) -> Result<(), String> {
    render_app_to_png_scrolled(app, viewport, 0.0, path)
}

pub(crate) fn render_app_to_png_scrolled(
    app: &crate::shell::CockpitApp,
    viewport: iced::Size,
    scroll_rel_y: f32,
    path: &std::path::Path,
) -> Result<(), String> {
    let mut renderer = super::super::engine::ink::new_test_renderer();
    let theme = app.theme();
    let palette = crate::theme::KilnPalette::for_mode(app.dark_mode);
    let element = app.view();
    let mut tree = iced::advanced::widget::Tree::new(&element);
    let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, viewport);
    let node = element.as_widget().layout(&mut tree, &renderer, &limits);
    let layout = iced::advanced::layout::Layout::new(&node);
    if scroll_rel_y > 0.0 {
        let mut snap = WorkspaceScrollSnap {
            rel_y: scroll_rel_y.clamp(0.0, 1.0),
            is_snapped: false,
        };
        element
            .as_widget()
            .operate(&mut tree, layout, &renderer, &mut snap);
    }
    let viewport_rect = iced::Rectangle::with_size(viewport);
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
        &viewport_rect,
    );
    let width = viewport.width.round().max(1.0) as usize;
    let height = viewport.height.round().max(1.0) as usize;
    let canvas = rasterize_tiny_skia(&mut renderer, (width, height), viewport_rect, palette)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    let bytes = canvas.encode_png();
    std::fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn rasterize_tiny_skia(
    renderer: &mut iced::Renderer,
    dims: (usize, usize),
    viewport_rect: iced::Rectangle,
    palette: crate::theme::KilnPalette,
) -> Result<super::bitmap::RgbaCanvas, String> {
    let (width, height) = dims;
    let width_u32 = u32::try_from(width).map_err(|_| format!("invalid width {width}"))?;
    let height_u32 = u32::try_from(height).map_err(|_| format!("invalid height {height}"))?;
    let skia = super::super::engine::ink::tiny_skia_renderer_mut(renderer)
        .ok_or_else(|| "expected tiny-skia secondary renderer".to_owned())?;
    let mut pixmap = tiny_skia::Pixmap::new(width_u32, height_u32)
        .ok_or_else(|| format!("tiny-skia Pixmap::new({width_u32}, {height_u32}) failed"))?;
    let mut clip_mask = tiny_skia::Mask::new(width_u32, height_u32)
        .ok_or_else(|| format!("tiny-skia Mask::new({width_u32}, {height_u32}) failed"))?;
    let vp = iced::advanced::graphics::Viewport::with_physical_size(
        iced::Size::new(width_u32, height_u32),
        1.0,
    );
    let empty_overlay: [&str; 0] = [];
    skia.draw(
        &mut pixmap.as_mut(),
        &mut clip_mask,
        &vp,
        &[viewport_rect],
        palette.background,
        &empty_overlay,
    );
    Ok(bgra_pixmap_to_rgba_canvas(&pixmap, width, height))
}

fn bgra_pixmap_to_rgba_canvas(
    pixmap: &tiny_skia::Pixmap,
    width: usize,
    height: usize,
) -> super::bitmap::RgbaCanvas {
    let src = pixmap.data();
    let mut pixels = vec![0u8; width.saturating_mul(height).saturating_mul(4)];
    for (dst, chunk) in pixels.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        if let ([dr, dg, db, da], &[b, g, r, a]) = (dst, chunk) {
            if a == 255 {
                *dr = r;
                *dg = g;
                *db = b;
                *da = 255;
            } else if a == 0 {
                *dr = 0;
                *dg = 0;
                *db = 0;
                *da = 255;
            } else {
                let alpha = u16::from(a);
                let half = alpha / 2;
                *dr = ((u16::from(r) * 255 + half) / alpha).min(255) as u8;
                *dg = ((u16::from(g) * 255 + half) / alpha).min(255) as u8;
                *db = ((u16::from(b) * 255 + half) / alpha).min(255) as u8;
                *da = 255;
            }
        }
    }
    super::bitmap::RgbaCanvas {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tiny_skia_rasterizer_renders_true_dark_canvas_colors_not_placeholder_gray()
    -> Result<(), String> {
        let modules = crate::core::CockpitModuleConfig::default();
        let (mut app, _) = crate::shell::CockpitApp::new(
            "http://127.0.0.1:8095".to_owned(),
            modules,
            crate::core::CockpitTab::Editor,
        );
        app.loading = false;
        app.dark_mode = true;
        let out = std::env::temp_dir().join("kiln_cockpit_tiny_skia_color_check.png");
        super::render_app_to_png(&app, iced::Size::new(1440.0, 900.0), &out)?;
        let bytes = std::fs::read(&out).map_err(|e| format!("read {}: {e}", out.display()))?;
        let img = super::super::compare::decode_uncompressed_png(&bytes)?;
        let _ = std::fs::remove_file(&out);
        let idx = (260 * img.width + 360) * 4;
        let &[r, g, b, _] = img
            .pixels
            .get(idx..idx + 4)
            .ok_or_else(|| "missing sampled pixel".to_owned())?
        else {
            return Err("invalid sampled pixel slice".to_owned());
        };
        if r >= 32 || g >= 32 || b >= 36 {
            return Err(format!(
                "dark Visual Editor canvas background must render true dark (#090A0C), got RGB=({r}, {g}, {b})"
            ));
        }
        Ok(())
    }

    #[test]
    fn tiny_skia_text_input_never_bleeds_outside_input_bounds() -> Result<(), String> {
        let palette = crate::theme::KilnPalette::for_mode(false);
        let input: iced::Element<'_, ()> = iced::widget::container(
            iced::widget::text_input(
                "placeholder",
                "MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM",
            )
            .style(crate::theme::input_style(palette))
            .padding([5, 8])
            .size(12)
            .width(iced::Length::Fixed(100.0)),
        )
        .padding([10, 10])
        .width(iced::Length::Fixed(320.0))
        .height(iced::Length::Fixed(60.0))
        .into();

        let viewport = iced::Size::new(320.0, 60.0);
        let viewport_rect = iced::Rectangle::with_size(viewport);
        let mut renderer = super::super::super::engine::ink::new_test_renderer();
        let theme = iced::Theme::Light;
        let mut tree = iced::advanced::widget::Tree::new(&input);
        let limits = iced::advanced::layout::Limits::new(iced::Size::ZERO, viewport);
        let node = input.as_widget().layout(&mut tree, &renderer, &limits);
        let layout = iced::advanced::layout::Layout::new(&node);
        input.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &iced::advanced::renderer::Style {
                text_color: iced::Color::BLACK,
            },
            layout,
            iced::mouse::Cursor::Unavailable,
            &viewport_rect,
        );
        let canvas = super::rasterize_tiny_skia(&mut renderer, (320, 60), viewport_rect, palette)?;
        let [bg_r, bg_g, bg_b, _] = palette.background.into_rgba8();
        // Input spans x=[10..110]; check x=[116..300], y=[12..44] has ZERO bled glyph ink.
        let mut bled_pixels = 0usize;
        for y in 12..44 {
            for x in 116..300 {
                let idx = (y * canvas.width + x) * 4;
                if let Some(&[r, g, b, _]) = canvas.pixels.get(idx..idx + 4)
                    && (r.abs_diff(bg_r) > 6 || g.abs_diff(bg_g) > 6 || b.abs_diff(bg_b) > 6)
                {
                    bled_pixels += 1;
                }
            }
        }
        if bled_pixels > 0 {
            return Err(format!(
                "TextInput overflowed and painted {bled_pixels} bled ink pixels outside x=[10..110]"
            ));
        }
        Ok(())
    }
}
