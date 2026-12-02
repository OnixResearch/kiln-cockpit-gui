//! Software RGBA pixel buffer with rectangle rasterization and PNG encoding.

pub(crate) struct RgbaCanvas {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<u8>,
}

impl RgbaCanvas {
    pub(crate) fn new(width: usize, height: usize, bg: iced::Color) -> Self {
        let [r, g, b, _a] = bg.into_rgba8();
        let mut pixels = vec![0u8; width.saturating_mul(height).saturating_mul(4)];
        for chunk in pixels.chunks_exact_mut(4) {
            if let [pr, pg, pb, pa] = chunk {
                *pr = r;
                *pg = g;
                *pb = b;
                *pa = 255;
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub(crate) fn blend_pixel(&mut self, pos: (i32, i32), rgb: [u8; 3], alpha: f32) {
        let (x, y) = pos;
        if x < 0 || y < 0 || alpha <= 0.001 {
            return;
        }
        let Ok(ux) = usize::try_from(x) else {
            return;
        };
        let Ok(uy) = usize::try_from(y) else {
            return;
        };
        if ux >= self.width || uy >= self.height {
            return;
        }
        let idx = (uy.saturating_mul(self.width).saturating_add(ux)).saturating_mul(4);
        let a = alpha.clamp(0.0, 1.0);
        let inv = 1.0 - a;
        let [r, g, b] = rgb;
        if let Some(dst) = self.pixels.get_mut(idx..idx + 4)
            && let [dr, dg, db, da] = dst
        {
            *dr = (f32::from(r) * a + f32::from(*dr) * inv).round() as u8;
            *dg = (f32::from(g) * a + f32::from(*dg) * inv).round() as u8;
            *db = (f32::from(b) * a + f32::from(*db) * inv).round() as u8;
            *da = 255;
        }
    }

    pub(crate) fn fill_rect(
        &mut self,
        rect: iced::Rectangle,
        clip: iced::Rectangle,
        color: iced::Color,
    ) {
        let Some(visible) = rect.intersection(&clip) else {
            return;
        };
        let [r, g, b, _] = color.into_rgba8();
        let alpha = color.a;
        if alpha <= 0.001 {
            return;
        }
        let Ok(w_i32) = i32::try_from(self.width) else {
            return;
        };
        let Ok(h_i32) = i32::try_from(self.height) else {
            return;
        };
        let Ok(x0) = usize::try_from((visible.x.floor() as i32).max(0)) else {
            return;
        };
        let Ok(y0) = usize::try_from((visible.y.floor() as i32).max(0)) else {
            return;
        };
        let Ok(x1) = usize::try_from(((visible.x + visible.width).ceil() as i32).clamp(0, w_i32))
        else {
            return;
        };
        let Ok(y1) = usize::try_from(((visible.y + visible.height).ceil() as i32).clamp(0, h_i32))
        else {
            return;
        };
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.fill_span((x0, y0, x1, y1), [r, g, b], alpha);
    }

    fn fill_span(&mut self, span: (usize, usize, usize, usize), rgb: [u8; 3], alpha: f32) {
        let (x0, y0, x1, y1) = span;
        let [r, g, b] = rgb;
        if alpha >= 0.999 {
            let px = [r, g, b, 255];
            for y in y0..y1 {
                let row_start = (y * self.width + x0) * 4;
                let row_end = (y * self.width + x1) * 4;
                if let Some(row_slice) = self.pixels.get_mut(row_start..row_end) {
                    for chunk in row_slice.chunks_exact_mut(4) {
                        chunk.copy_from_slice(&px);
                    }
                }
            }
        } else {
            for y in y0..y1 {
                let Ok(iy) = i32::try_from(y) else {
                    continue;
                };
                for x in x0..x1 {
                    let Ok(ix) = i32::try_from(x) else {
                        continue;
                    };
                    self.blend_pixel((ix, iy), rgb, alpha);
                }
            }
        }
    }

    pub(crate) fn stroke_rect(
        &mut self,
        rect: iced::Rectangle,
        clip: iced::Rectangle,
        width: f32,
        color: iced::Color,
    ) {
        if width <= 0.0 || color.a <= 0.001 || rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let w = width.max(1.0);
        self.fill_rect(
            iced::Rectangle::new(rect.position(), iced::Size::new(rect.width, w)),
            clip,
            color,
        );
        self.fill_rect(
            iced::Rectangle::new(
                iced::Point::new(rect.x, (rect.y + rect.height - w).max(rect.y)),
                iced::Size::new(rect.width, w),
            ),
            clip,
            color,
        );
        self.fill_rect(
            iced::Rectangle::new(rect.position(), iced::Size::new(w, rect.height)),
            clip,
            color,
        );
        self.fill_rect(
            iced::Rectangle::new(
                iced::Point::new((rect.x + rect.width - w).max(rect.x), rect.y),
                iced::Size::new(w, rect.height),
            ),
            clip,
            color,
        );
    }

    pub(crate) fn encode_png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(self.height * (1 + self.width * 4));
        for y in 0..self.height {
            raw.push(0u8);
            let start = y * self.width * 4;
            let end = start + self.width * 4;
            if let Some(row_slice) = self.pixels.get(start..end) {
                raw.extend_from_slice(row_slice);
            }
        }
        let zlib = encode_uncompressed_zlib(&raw);
        let mut png = Vec::with_capacity(zlib.len() + 64);
        png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
        let w_u32 = u32::try_from(self.width).expect("canvas width fits in u32");
        let h_u32 = u32::try_from(self.height).expect("canvas height fits in u32");
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&w_u32.to_be_bytes());
        ihdr.extend_from_slice(&h_u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        super::blit::push_png_chunk(&mut png, *b"IHDR", &ihdr);
        super::blit::push_png_chunk(&mut png, *b"IDAT", &zlib);
        super::blit::push_png_chunk(&mut png, *b"IEND", &[]);
        png
    }
}

fn encode_uncompressed_zlib(raw: &[u8]) -> Vec<u8> {
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65_535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut offset = 0usize;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65_535);
        let is_final = offset + chunk_len >= raw.len();
        zlib.push(u8::from(is_final));
        let len_u16 = u16::try_from(chunk_len).expect("chunk_len <= 65535");
        let nlen_u16 = !len_u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&nlen_u16.to_le_bytes());
        if let Some(slice) = raw.get(offset..offset + chunk_len) {
            zlib.extend_from_slice(slice);
        }
        offset += chunk_len;
    }
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &byte in raw {
        s1 = (s1 + u32::from(byte)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let adler = (s2 << 16) | s1;
    zlib.extend_from_slice(&adler.to_be_bytes());
    zlib
}
