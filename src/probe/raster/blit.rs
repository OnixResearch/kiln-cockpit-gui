//! Glyph rasterization onto `RgbaCanvas`, PNG chunk framing, and color conversion.

pub(crate) struct TextDrawParams {
    pub(crate) bounds: iced::Rectangle,
    pub(crate) color: iced::Color,
    pub(crate) horizontal_alignment: iced::alignment::Horizontal,
    pub(crate) vertical_alignment: iced::alignment::Vertical,
    pub(crate) clip: iced::Rectangle,
    pub(crate) transformation: iced::Transformation,
}

impl super::bitmap::RgbaCanvas {
    pub(crate) fn draw_cosmic_buffer(
        &mut self,
        font_system: &mut iced::advanced::graphics::text::cosmic_text::FontSystem,
        swash: &mut iced::advanced::graphics::text::cosmic_text::SwashCache,
        buffer: &iced::advanced::graphics::text::cosmic_text::Buffer,
        params: &TextDrawParams,
    ) {
        let bounds = params.bounds * params.transformation;
        let x = match params.horizontal_alignment {
            iced::alignment::Horizontal::Left => bounds.x,
            iced::alignment::Horizontal::Center => bounds.x - bounds.width * 0.5,
            iced::alignment::Horizontal::Right => bounds.x - bounds.width,
        };
        let y = match params.vertical_alignment {
            iced::alignment::Vertical::Top => bounds.y,
            iced::alignment::Vertical::Center => bounds.y - bounds.height * 0.5,
            iced::alignment::Vertical::Bottom => bounds.y - bounds.height,
        };
        let scale = params.transformation.scale_factor();
        let clip_rect = (
            params.clip.x.floor() as i32,
            params.clip.y.floor() as i32,
            (params.clip.x + params.clip.width).ceil() as i32,
            (params.clip.y + params.clip.height).ceil() as i32,
        );
        for run in buffer.layout_runs() {
            let line_y_px = (run.line_y * scale).round() as i32;
            for glyph in run.glyphs {
                let physical = glyph.physical((x, y), scale);
                let Some(image) = swash.get_image_uncached(font_system, physical.cache_key) else {
                    continue;
                };
                let gx = physical.x + image.placement.left;
                let gy = physical.y - image.placement.top + line_y_px;
                let base_color = glyph.color_opt.map_or(params.color, |c| {
                    let [r, g, b, a] = c.as_rgba();
                    iced::Color::from_rgba8(r, g, b, f32::from(a) / 255.0)
                });
                self.draw_swash_image(&image, (gx, gy), clip_rect, base_color);
            }
        }
    }

    fn draw_swash_image(
        &mut self,
        image: &iced::advanced::graphics::text::cosmic_text::SwashImage,
        origin: (i32, i32),
        clip_rect: (i32, i32, i32, i32),
        base_color: iced::Color,
    ) {
        let Ok(w) = usize::try_from(image.placement.width) else {
            return;
        };
        let Ok(h) = usize::try_from(image.placement.height) else {
            return;
        };
        if w == 0 || h == 0 {
            return;
        }
        match image.content {
            iced::advanced::graphics::text::cosmic_text::SwashContent::Mask => {
                self.draw_mask_glyph(&image.data, (w, h), origin, clip_rect, base_color);
            }
            iced::advanced::graphics::text::cosmic_text::SwashContent::Color => {
                self.draw_color_glyph(&image.data, (w, h), origin, clip_rect, base_color.a);
            }
            iced::advanced::graphics::text::cosmic_text::SwashContent::SubpixelMask => {}
        }
    }

    fn draw_mask_glyph(
        &mut self,
        data: &[u8],
        dims: (usize, usize),
        origin: (i32, i32),
        clip_rect: (i32, i32, i32, i32),
        base_color: iced::Color,
    ) {
        let (w, h) = dims;
        let (gx, gy) = origin;
        let (clip_x0, clip_y0, clip_x1, clip_y1) = clip_rect;
        let [cr, cg, cb, _] = base_color.into_rgba8();
        for row_idx in 0..h {
            let Ok(row_i32) = i32::try_from(row_idx) else {
                continue;
            };
            let py = gy + row_i32;
            if py < clip_y0 || py >= clip_y1 {
                continue;
            }
            for col_idx in 0..w {
                let Ok(col_i32) = i32::try_from(col_idx) else {
                    continue;
                };
                let px = gx + col_i32;
                if px < clip_x0 || px >= clip_x1 {
                    continue;
                }
                if let Some(&cov) = data.get(row_idx * w + col_idx)
                    && cov > 0
                {
                    let a = (f32::from(cov) / 255.0) * base_color.a;
                    self.blend_pixel((px, py), [cr, cg, cb], a);
                }
            }
        }
    }

    fn draw_color_glyph(
        &mut self,
        data: &[u8],
        dims: (usize, usize),
        origin: (i32, i32),
        clip_rect: (i32, i32, i32, i32),
        base_alpha: f32,
    ) {
        let (w, h) = dims;
        let (gx, gy) = origin;
        let (clip_x0, clip_y0, clip_x1, clip_y1) = clip_rect;
        for row_idx in 0..h {
            let Ok(row_i32) = i32::try_from(row_idx) else {
                continue;
            };
            let py = gy + row_i32;
            if py < clip_y0 || py >= clip_y1 {
                continue;
            }
            for col_idx in 0..w {
                let Ok(col_i32) = i32::try_from(col_idx) else {
                    continue;
                };
                let px = gx + col_i32;
                if px < clip_x0 || px >= clip_x1 {
                    continue;
                }
                let off = (row_idx * w + col_idx) * 4;
                if let Some(&[r, g, b, a_byte]) = data.get(off..off + 4)
                    && a_byte > 0
                {
                    let a = (f32::from(a_byte) / 255.0) * base_alpha;
                    self.blend_pixel((px, py), [r, g, b], a);
                }
            }
        }
    }
}

pub(crate) fn png_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub(crate) fn push_png_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    let len_u32 = u32::try_from(data.len()).expect("png chunk fits u32");
    out.extend_from_slice(&len_u32.to_be_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(&tag);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&png_crc32(&crc_buf).to_be_bytes());
}

pub(crate) fn background_to_color(bg: &iced::Background) -> iced::Color {
    match bg {
        iced::Background::Color(c) => *c,
        iced::Background::Gradient(g) => match g {
            iced::Gradient::Linear(lin) => lin
                .stops
                .iter()
                .flatten()
                .next()
                .map_or(iced::Color::TRANSPARENT, |s| s.color),
        },
    }
}

pub(super) fn paint_text_item(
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
    match txt {
        iced::advanced::graphics::text::Text::Paragraph {
            paragraph,
            position,
            color,
            clip_bounds,
            transformation,
        } => {
            let Some(para) = paragraph.upgrade() else {
                return;
            };
            let tx = *transformation * item_tx;
            let Some(clip) = (*clip_bounds * tx)
                .intersection(&item_clip)
                .and_then(|c| c.intersection(&layer_clip))
            else {
                return;
            };
            let params = TextDrawParams {
                bounds: iced::Rectangle::new(*position, paragraph.min_bounds),
                color: *color,
                horizontal_alignment: paragraph.horizontal_alignment,
                vertical_alignment: paragraph.vertical_alignment,
                clip,
                transformation: tx,
            };
            canvas.draw_cosmic_buffer(fs, swash, para.buffer(), &params);
        }
        iced::advanced::graphics::text::Text::Editor { .. } => {
            super::deck::paint_editor_text_item(canvas, fs, swash, txt, ctx);
        }
        iced::advanced::graphics::text::Text::Cached { .. } => {
            super::deck::paint_cached_text_item(canvas, fs, (swash, text_cache), txt, ctx);
        }
        iced::advanced::graphics::text::Text::Raw { .. } => {}
    }
}
