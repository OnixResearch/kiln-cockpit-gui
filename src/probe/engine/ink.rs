//! Headless tiny-skia renderer helpers and drawn-layer primitive extraction.

pub(crate) fn new_test_renderer() -> iced::Renderer {
    iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        crate::views::FONT_SANS,
        iced::Pixels(14.0),
    ))
}

pub(crate) fn tiny_skia_renderer_mut(
    renderer: &mut iced::Renderer,
) -> Option<&mut iced_tiny_skia::Renderer> {
    match renderer {
        iced::Renderer::Secondary(skia) => Some(skia),
        iced::Renderer::Primary(_) => None,
    }
}

pub(crate) fn tiny_skia_layers(renderer: &mut iced::Renderer) -> &[iced_tiny_skia::Layer] {
    match renderer {
        iced::Renderer::Secondary(skia) => skia.layers(),
        iced::Renderer::Primary(_) => &[],
    }
}

pub(crate) fn extract_drawn_quads(
    renderer: &mut iced::Renderer,
) -> Vec<super::model::DrawnQuadSample> {
    let layers = tiny_skia_layers(renderer);
    let capacity: usize = layers.iter().map(|layer| layer.quads.len()).sum();
    let mut out = Vec::with_capacity(capacity);
    for (layer_idx, layer) in layers.iter().enumerate() {
        for (quad, bg) in &layer.quads {
            let color = super::super::raster::blit::background_to_color(bg);
            if color.a >= 0.85 && quad.bounds.width >= 8.0 && quad.bounds.height >= 8.0 {
                out.push(super::model::DrawnQuadSample {
                    bounds: quad.bounds,
                    color,
                    layer_idx,
                });
            }
        }
    }
    out
}

pub(crate) fn extract_drawn_texts(
    renderer: &mut iced::Renderer,
) -> Vec<super::model::DrawnTextSample> {
    let layers = tiny_skia_layers(renderer);
    let capacity: usize = layers
        .iter()
        .flat_map(|layer| layer.text.iter())
        .map(|item| item.as_slice().len())
        .sum();
    let mut out = Vec::with_capacity(capacity);
    for (layer_idx, layer) in layers.iter().enumerate() {
        for item in &layer.text {
            let item_clip = item.clip_bounds();
            let item_tx = item.transformation();
            for txt in item.as_slice() {
                if let Some(sample) = extract_text_item(txt, item_clip, item_tx, layer_idx) {
                    out.push(sample);
                }
            }
        }
    }
    out
}

fn extract_text_item(
    txt: &iced::advanced::graphics::text::Text,
    item_clip: iced::Rectangle,
    item_tx: iced::Transformation,
    layer_idx: usize,
) -> Option<super::model::DrawnTextSample> {
    match txt {
        iced::advanced::graphics::text::Text::Paragraph {
            paragraph,
            position,
            color,
            clip_bounds,
            transformation,
        } => Some(build_paragraph_sample(
            paragraph,
            *position,
            *color,
            (*clip_bounds, item_clip),
            *transformation * item_tx,
            layer_idx,
        )),
        iced::advanced::graphics::text::Text::Cached {
            content,
            bounds,
            color,
            clip_bounds,
            ..
        } => {
            let b = *bounds * item_tx;
            Some(super::model::DrawnTextSample {
                content: content.clone(),
                bounds: b,
                clip_bounds: *clip_bounds * item_tx,
                min_bounds: b.size(),
                color: *color,
                from_canvas: true,
                layer_idx,
            })
        }
        iced::advanced::graphics::text::Text::Editor {
            editor: _,
            position,
            color,
            clip_bounds,
            transformation,
        } => {
            let tx = *transformation * item_tx;
            let pos = *position * tx;
            let clip = (*clip_bounds * tx)
                .intersection(&item_clip)
                .unwrap_or(*clip_bounds * tx);
            Some(super::model::DrawnTextSample {
                content: String::new(),
                bounds: iced::Rectangle::new(pos, clip.size()),
                clip_bounds: clip,
                min_bounds: iced::Size::ZERO,
                color: *color,
                from_canvas: false,
                layer_idx,
            })
        }
        iced::advanced::graphics::text::Text::Raw { .. } => None,
    }
}

fn build_paragraph_sample(
    paragraph: &iced::advanced::graphics::text::paragraph::Weak,
    position: iced::Point,
    color: iced::Color,
    clips: (iced::Rectangle, iced::Rectangle),
    tx: iced::Transformation,
    layer_idx: usize,
) -> super::model::DrawnTextSample {
    let mut pos = position * tx;
    let min_bounds = paragraph.min_bounds * tx.scale_factor();
    match paragraph.horizontal_alignment {
        iced::alignment::Horizontal::Center => pos.x -= min_bounds.width * 0.5,
        iced::alignment::Horizontal::Right => pos.x -= min_bounds.width,
        iced::alignment::Horizontal::Left => {}
    }
    match paragraph.vertical_alignment {
        iced::alignment::Vertical::Center => pos.y -= min_bounds.height * 0.5,
        iced::alignment::Vertical::Bottom => pos.y -= min_bounds.height,
        iced::alignment::Vertical::Top => {}
    }
    let (clip_bounds, item_clip) = clips;
    let clip = (clip_bounds * tx)
        .intersection(&item_clip)
        .unwrap_or(clip_bounds * tx);
    let content = paragraph
        .upgrade()
        .map(|p| {
            p.buffer()
                .lines
                .iter()
                .map(|line| line.text())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    super::model::DrawnTextSample {
        content,
        bounds: iced::Rectangle::new(pos, min_bounds),
        clip_bounds: clip,
        min_bounds,
        color,
        from_canvas: false,
        layer_idx,
    }
}
