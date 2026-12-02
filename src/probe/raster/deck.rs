//! Offscreen app rendering into `RgbaCanvas` and PNG output with scroll snapping.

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
    let mut canvas = super::bitmap::RgbaCanvas::new(width, height, palette.background);
    paint_all_layers(&mut canvas, &mut renderer, viewport_rect, &palette)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    let bytes = canvas.encode_png();
    std::fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn paint_all_layers(
    canvas: &mut super::bitmap::RgbaCanvas,
    renderer: &mut iced::Renderer,
    viewport_rect: iced::Rectangle,
    palette: &crate::theme::KilnPalette,
) -> Result<(), String> {
    let mut swash = iced::advanced::graphics::text::cosmic_text::SwashCache::new();
    let mut text_cache = iced::advanced::graphics::text::Cache::new();
    for layer in super::super::engine::ink::tiny_skia_layers(renderer) {
        let Some(layer_clip) = layer.bounds.intersection(&viewport_rect) else {
            continue;
        };
        paint_layer_quads_and_prims(canvas, layer, layer_clip, palette);
        let Ok(mut fs_guard) = iced::advanced::graphics::text::font_system().write() else {
            return Err("failed to lock cosmic_text font_system".to_owned());
        };
        let fs = fs_guard.raw();
        for item in &layer.text {
            let item_tx = item.transformation();
            let item_clip = item.clip_bounds() * item_tx;
            for txt in item.as_slice() {
                super::blit::paint_text_item(
                    canvas,
                    fs,
                    (&mut swash, &mut text_cache),
                    txt,
                    (item_tx, item_clip, layer_clip),
                );
            }
        }
    }
    Ok(())
}

fn paint_layer_quads_and_prims(
    canvas: &mut super::bitmap::RgbaCanvas,
    layer: &iced_tiny_skia::Layer,
    layer_clip: iced::Rectangle,
    palette: &crate::theme::KilnPalette,
) {
    for (quad, bg) in &layer.quads {
        let color = super::blit::background_to_color(bg);
        canvas.fill_rect(quad.bounds, layer_clip, color);
        if quad.border.width > 0.0 {
            canvas.stroke_rect(
                quad.bounds,
                layer_clip,
                quad.border.width,
                quad.border.color,
            );
        }
    }
    for item in &layer.primitives {
        let tx = item.transformation();
        let Some(prim_clip) = (item.clip_bounds() * tx).intersection(&layer_clip) else {
            continue;
        };
        for prim in item.as_slice() {
            let bounds = prim.visible_bounds() * tx;
            let tint = iced::Color::from_rgba(
                palette.primary.r,
                palette.primary.g,
                palette.primary.b,
                0.16,
            );
            canvas.fill_rect(bounds, prim_clip, tint);
            canvas.stroke_rect(bounds, prim_clip, 1.0, palette.border);
        }
    }
}

pub(super) fn paint_cached_text_item(
    canvas: &mut super::bitmap::RgbaCanvas,
    fs: &mut iced::advanced::graphics::text::cosmic_text::FontSystem,
    caches: (
        &mut iced::advanced::graphics::text::cosmic_text::SwashCache,
        &mut iced::advanced::graphics::text::Cache,
    ),
    txt: &iced::advanced::graphics::text::Text,
    ctx: (iced::Transformation, iced::Rectangle, iced::Rectangle),
) {
    let (swash, text_cache) = caches;
    let (item_tx, item_clip, layer_clip) = ctx;
    let iced::advanced::graphics::text::Text::Cached {
        content,
        bounds,
        color,
        size,
        line_height,
        font,
        horizontal_alignment,
        vertical_alignment,
        shaping,
        clip_bounds,
    } = txt
    else {
        return;
    };
    let Some(clip) = (*clip_bounds * item_tx)
        .intersection(&item_clip)
        .and_then(|c| c.intersection(&layer_clip))
    else {
        return;
    };
    let key = iced::advanced::graphics::text::cache::Key {
        bounds: bounds.size(),
        content,
        font: *font,
        size: f32::from(*size),
        line_height: f32::from(*line_height),
        shaping: *shaping,
    };
    let (_, entry) = text_cache.allocate(fs, key);
    let params = super::blit::TextDrawParams {
        bounds: iced::Rectangle {
            width: entry.min_bounds.width,
            height: entry.min_bounds.height,
            ..*bounds
        },
        color: *color,
        horizontal_alignment: *horizontal_alignment,
        vertical_alignment: *vertical_alignment,
        clip,
        transformation: item_tx,
    };
    canvas.draw_cosmic_buffer(fs, swash, &entry.buffer, &params);
}

pub(super) fn paint_editor_text_item(
    canvas: &mut super::bitmap::RgbaCanvas,
    fs: &mut iced::advanced::graphics::text::cosmic_text::FontSystem,
    swash: &mut iced::advanced::graphics::text::cosmic_text::SwashCache,
    txt: &iced::advanced::graphics::text::Text,
    ctx: (iced::Transformation, iced::Rectangle, iced::Rectangle),
) {
    let (item_tx, item_clip, layer_clip) = ctx;
    let iced::advanced::graphics::text::Text::Editor {
        editor,
        position,
        color,
        clip_bounds,
        transformation,
    } = txt
    else {
        return;
    };
    let Some(ed) = editor.upgrade() else {
        return;
    };
    let tx = *transformation * item_tx;
    let Some(clip) = (*clip_bounds * tx)
        .intersection(&item_clip)
        .and_then(|c| c.intersection(&layer_clip))
    else {
        return;
    };
    let params = super::blit::TextDrawParams {
        bounds: iced::Rectangle::new(*position, editor.bounds),
        color: *color,
        horizontal_alignment: iced::alignment::Horizontal::Left,
        vertical_alignment: iced::alignment::Vertical::Top,
        clip,
        transformation: tx,
    };
    canvas.draw_cosmic_buffer(fs, swash, ed.buffer(), &params);
}
