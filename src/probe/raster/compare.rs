//! Pure RGBA PNG decoder (for uncompressed `RgbaCanvas` PNGs), pixel diff analyzer,
//! diff-heatmap generator, and side-by-side / contact-sheet compositor.

use super::bitmap::RgbaCanvas;

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const MAX_DECODE_DIM: usize = 8_192;
const CHANNEL_DIFF_THRESHOLD: u8 = 4;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PixelDiffReport {
    pub(crate) label: String,
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) total_pixels: usize,
    pub(crate) changed_pixels: usize,
    pub(crate) changed_pct: f64,
    pub(crate) mean_abs_delta: f64,
    pub(crate) max_channel_delta: u8,
    pub(crate) blake3_a: String,
    pub(crate) blake3_b: String,
    pub(crate) changed_bbox: Option<[usize; 4]>,
}

/// Decode an uncompressed RGBA PNG produced by [`RgbaCanvas::encode_png`].
pub(crate) fn decode_uncompressed_png(bytes: &[u8]) -> Result<RgbaCanvas, String> {
    if bytes.get(..8) != Some(&PNG_SIG) {
        return Err("invalid PNG signature".to_owned());
    }
    let mut offset = 8usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut idat = Vec::new();
    while offset.saturating_add(12) <= bytes.len() {
        let len_slice = bytes
            .get(offset..offset + 4)
            .ok_or_else(|| "truncated PNG chunk length".to_owned())?;
        let chunk_len = u32::from_be_bytes([
            *len_slice.first().unwrap_or(&0),
            *len_slice.get(1).unwrap_or(&0),
            *len_slice.get(2).unwrap_or(&0),
            *len_slice.get(3).unwrap_or(&0),
        ]) as usize;
        let kind = bytes
            .get(offset + 4..offset + 8)
            .ok_or_else(|| "truncated PNG chunk type".to_owned())?;
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(chunk_len)
            .ok_or_else(|| "PNG chunk length overflow".to_owned())?;
        let data = bytes
            .get(data_start..data_end)
            .ok_or_else(|| "truncated PNG chunk body".to_owned())?;
        match kind {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err("truncated IHDR chunk".to_owned());
                }
                let w = u32::from_be_bytes([
                    *data.first().unwrap_or(&0),
                    *data.get(1).unwrap_or(&0),
                    *data.get(2).unwrap_or(&0),
                    *data.get(3).unwrap_or(&0),
                ]) as usize;
                let h = u32::from_be_bytes([
                    *data.get(4).unwrap_or(&0),
                    *data.get(5).unwrap_or(&0),
                    *data.get(6).unwrap_or(&0),
                    *data.get(7).unwrap_or(&0),
                ]) as usize;
                if w == 0 || h == 0 || w > MAX_DECODE_DIM || h > MAX_DECODE_DIM {
                    return Err(format!("invalid PNG dimensions {w}x{h}"));
                }
                if data.get(8) != Some(&8) || data.get(9) != Some(&6) {
                    return Err("expected 8-bit RGBA PNG".to_owned());
                }
                width = w;
                height = h;
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        offset = data_end.saturating_add(4);
    }
    if width == 0 || height == 0 || idat.is_empty() {
        return Err("missing IHDR or IDAT in PNG".to_owned());
    }
    let raw = decode_uncompressed_zlib(&idat)?;
    let stride = width
        .checked_mul(4)
        .and_then(|s| s.checked_add(1))
        .ok_or_else(|| "PNG scanline stride overflow".to_owned())?;
    let expected = stride
        .checked_mul(height)
        .ok_or_else(|| "PNG raw length overflow".to_owned())?;
    if raw.len() != expected {
        return Err(format!(
            "PNG raw byte length mismatch: got {}, expected {expected}",
            raw.len()
        ));
    }
    let mut pixels = Vec::with_capacity(width.saturating_mul(height).saturating_mul(4));
    for y in 0..height {
        let row_start = y.saturating_mul(stride);
        if raw.get(row_start) != Some(&0) {
            return Err(format!("unsupported PNG filter byte on row {y}"));
        }
        let row_data = raw
            .get(row_start + 1..row_start + stride)
            .ok_or_else(|| format!("truncated PNG scanline {y}"))?;
        pixels.extend_from_slice(row_data);
    }
    Ok(RgbaCanvas {
        width,
        height,
        pixels,
    })
}

fn decode_uncompressed_zlib(zlib: &[u8]) -> Result<Vec<u8>, String> {
    if zlib.len() < 6 {
        return Err("truncated zlib stream".to_owned());
    }
    let mut offset = 2usize;
    let mut out = Vec::with_capacity(zlib.len());
    let payload_end = zlib.len().saturating_sub(4);
    while offset < payload_end {
        let header = *zlib
            .get(offset)
            .ok_or_else(|| "truncated deflate block header".to_owned())?;
        let is_final = (header & 0x01) != 0;
        let btype = (header >> 1) & 0x03;
        if btype != 0 {
            return Err(format!(
                "expected uncompressed deflate block (btype=0), got btype={btype}"
            ));
        }
        let len_lo = *zlib.get(offset + 1).ok_or_else(|| "truncated len".to_owned())?;
        let len_hi = *zlib.get(offset + 2).ok_or_else(|| "truncated len".to_owned())?;
        let nlen_lo = *zlib.get(offset + 3).ok_or_else(|| "truncated nlen".to_owned())?;
        let nlen_hi = *zlib.get(offset + 4).ok_or_else(|| "truncated nlen".to_owned())?;
        let len = u16::from_le_bytes([len_lo, len_hi]);
        let nlen = u16::from_le_bytes([nlen_lo, nlen_hi]);
        if len != !nlen {
            return Err("invalid uncompressed deflate block length check".to_owned());
        }
        let data_start = offset + 5;
        let data_end = data_start.saturating_add(usize::from(len));
        let slice = zlib
            .get(data_start..data_end)
            .ok_or_else(|| "truncated uncompressed deflate data".to_owned())?;
        out.extend_from_slice(slice);
        offset = data_end;
        if is_final {
            break;
        }
    }
    Ok(out)
}

/// Compare two equally sized canvases pixel-by-pixel and build a diff-heatmap canvas.
pub(crate) fn compare_canvases(
    a: &RgbaCanvas,
    b: &RgbaCanvas,
    label: &str,
) -> Result<(PixelDiffReport, RgbaCanvas), String> {
    if a.width != b.width || a.height != b.height {
        return Err(format!(
            "{label}: dimension mismatch {}x{} vs {}x{}",
            a.width, a.height, b.width, b.height
        ));
    }
    let width = a.width;
    let height = a.height;
    let total_pixels = width.saturating_mul(height);
    let mut diff_pixels = Vec::with_capacity(a.pixels.len());
    let mut changed_pixels = 0usize;
    let mut delta_sum = 0u64;
    let mut max_channel_delta = 0u8;
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0usize;
    let mut max_y = 0usize;

    for idx in 0..total_pixels {
        let base = idx.saturating_mul(4);
        let pa = a.pixels.get(base..base + 4).unwrap_or(&[0, 0, 0, 255]);
        let pb = b.pixels.get(base..base + 4).unwrap_or(&[0, 0, 0, 255]);
        let dr = pa.first().copied().unwrap_or(0).abs_diff(pb.first().copied().unwrap_or(0));
        let dg = pa.get(1).copied().unwrap_or(0).abs_diff(pb.get(1).copied().unwrap_or(0));
        let db = pa.get(2).copied().unwrap_or(0).abs_diff(pb.get(2).copied().unwrap_or(0));
        let px_max = dr.max(dg).max(db);
        delta_sum = delta_sum.saturating_add(u64::from(dr) + u64::from(dg) + u64::from(db));
        max_channel_delta = max_channel_delta.max(px_max);
        if px_max > CHANNEL_DIFF_THRESHOLD {
            changed_pixels = changed_pixels.saturating_add(1);
            let x = idx % width;
            let y = idx / width;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            let intensity = px_max.saturating_mul(2).max(160);
            diff_pixels.extend_from_slice(&[intensity, 28, 96, 255]);
        } else {
            let luma = (u16::from(pb.first().copied().unwrap_or(0))
                + u16::from(pb.get(1).copied().unwrap_or(0))
                + u16::from(pb.get(2).copied().unwrap_or(0)))
                / 6;
            let g = u8::try_from(luma.min(255)).unwrap_or(0);
            diff_pixels.extend_from_slice(&[g, g, g, 255]);
        }
    }

    let mut diff_canvas = RgbaCanvas {
        width,
        height,
        pixels: diff_pixels,
    };
    let changed_bbox = (changed_pixels > 0).then_some([min_x, min_y, max_x, max_y]);
    if let Some([x0, y0, x1, y1]) = changed_bbox {
        let clip = iced::Rectangle::with_size(iced::Size::new(width as f32, height as f32));
        let rect = iced::Rectangle::new(
            iced::Point::new(x0 as f32, y0 as f32),
            iced::Size::new((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32),
        );
        diff_canvas.stroke_rect(rect, clip, 2.0, iced::Color::from_rgb8(0, 224, 128));
    }

    let denom = total_pixels.max(1) as f64;
    let report = PixelDiffReport {
        label: label.to_owned(),
        width,
        height,
        total_pixels,
        changed_pixels,
        changed_pct: (changed_pixels as f64) * 100.0 / denom,
        mean_abs_delta: (delta_sum as f64) / (denom * 3.0),
        max_channel_delta,
        blake3_a: blake3::hash(&a.pixels).to_hex().to_string(),
        blake3_b: blake3::hash(&b.pixels).to_hex().to_string(),
        changed_bbox,
    };
    Ok((report, diff_canvas))
}

/// Downscale a canvas by an integer factor (2x) using 2x2 box averaging.
pub(crate) fn downscale_half(src: &RgbaCanvas) -> RgbaCanvas {
    let w = (src.width / 2).max(1);
    let h = (src.height / 2).max(1);
    let mut pixels = vec![0u8; w.saturating_mul(h).saturating_mul(4)];
    for y in 0..h {
        let sy0 = (y * 2).min(src.height.saturating_sub(1));
        let sy1 = (sy0 + 1).min(src.height.saturating_sub(1));
        for x in 0..w {
            let sx0 = (x * 2).min(src.width.saturating_sub(1));
            let sx1 = (sx0 + 1).min(src.width.saturating_sub(1));
            let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
            let mut sums = [0u32; 3];
            for (cx, cy) in coords {
                let sidx = (cy.saturating_mul(src.width).saturating_add(cx)).saturating_mul(4);
                if let Some(px) = src.pixels.get(sidx..sidx + 4) {
                    sums[0] += u32::from(*px.first().unwrap_or(&0));
                    sums[1] += u32::from(*px.get(1).unwrap_or(&0));
                    sums[2] += u32::from(*px.get(2).unwrap_or(&0));
                }
            }
            let didx = (y.saturating_mul(w).saturating_add(x)).saturating_mul(4);
            if let Some(dst) = pixels.get_mut(didx..didx + 4)
                && let [dr, dg, db, da] = dst
            {
                *dr = u8::try_from(sums[0] / 4).unwrap_or(0);
                *dg = u8::try_from(sums[1] / 4).unwrap_or(0);
                *db = u8::try_from(sums[2] / 4).unwrap_or(0);
                *da = 255;
            }
        }
    }
    RgbaCanvas {
        width: w,
        height: h,
        pixels,
    }
}

/// Blit `src` onto `dst` at `(ox, oy)` without alpha blending.
pub(crate) fn blit_canvas(dst: &mut RgbaCanvas, src: &RgbaCanvas, ox: usize, oy: usize) {
    for y in 0..src.height {
        let dy = oy.saturating_add(y);
        if dy >= dst.height {
            break;
        }
        let copy_w = src.width.min(dst.width.saturating_sub(ox));
        let s_start = y.saturating_mul(src.width).saturating_mul(4);
        let d_start = (dy.saturating_mul(dst.width).saturating_add(ox)).saturating_mul(4);
        let byte_len = copy_w.saturating_mul(4);
        if let (Some(src_row), Some(dst_row)) = (
            src.pixels.get(s_start..s_start + byte_len),
            dst.pixels.get_mut(d_start..d_start + byte_len),
        ) {
            dst_row.copy_from_slice(src_row);
        }
    }
}

/// Arrange equal-aspect tiles (each downscaled 2x) into a contact-sheet grid.
pub(crate) fn compose_contact_sheet(
    tiles: &[&RgbaCanvas],
    cols: usize,
    bg: iced::Color,
) -> RgbaCanvas {
    let cols = cols.max(1);
    let scaled: Vec<RgbaCanvas> = tiles.iter().map(|t| downscale_half(t)).collect();
    let tile_w = scaled.iter().map(|c| c.width).max().unwrap_or(1);
    let tile_h = scaled.iter().map(|c| c.height).max().unwrap_or(1);
    let rows = scaled.len().div_ceil(cols).max(1);
    let pad = 16usize;
    let total_w = cols.saturating_mul(tile_w) + (cols + 1).saturating_mul(pad);
    let total_h = rows.saturating_mul(tile_h) + (rows + 1).saturating_mul(pad);
    let mut sheet = RgbaCanvas::new(total_w, total_h, bg);
    let clip = iced::Rectangle::with_size(iced::Size::new(total_w as f32, total_h as f32));
    for (idx, tile) in scaled.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let ox = pad + col.saturating_mul(tile_w + pad);
        let oy = pad + row.saturating_mul(tile_h + pad);
        blit_canvas(&mut sheet, tile, ox, oy);
        let border = iced::Rectangle::new(
            iced::Point::new(ox as f32, oy as f32),
            iced::Size::new(tile.width as f32, tile.height as f32),
        );
        sheet.stroke_rect(border, clip, 2.0, iced::Color::from_rgb8(110, 125, 145));
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_roundtrip_and_diff_detects_changed_region() -> Result<(), String> {
        let a = RgbaCanvas::new(32, 24, iced::Color::from_rgb8(16, 20, 26));
        let mut b = RgbaCanvas::new(32, 24, iced::Color::from_rgb8(16, 20, 26));
        let clip = iced::Rectangle::with_size(iced::Size::new(32.0, 24.0));
        b.fill_rect(
            iced::Rectangle::new(iced::Point::new(8.0, 6.0), iced::Size::new(10.0, 8.0)),
            clip,
            iced::Color::from_rgb8(240, 80, 40),
        );
        let a_rt = decode_uncompressed_png(&a.encode_png())?;
        let b_rt = decode_uncompressed_png(&b.encode_png())?;
        let (same, _) = compare_canvases(&a, &a_rt, "roundtrip")?;
        if same.changed_pixels != 0 {
            return Err(format!("expected 0 changed pixels, got {}", same.changed_pixels));
        }
        let (diff, _heatmap) = compare_canvases(&a_rt, &b_rt, "rect_change")?;
        if diff.changed_pixels != 80 {
            return Err(format!("expected 80 changed pixels, got {}", diff.changed_pixels));
        }
        if diff.changed_bbox != Some([8, 6, 17, 13]) {
            return Err(format!("unexpected bbox: {:?}", diff.changed_bbox));
        }
        let sheet = compose_contact_sheet(&[&a_rt, &b_rt], 2, iced::Color::BLACK);
        if sheet.width == 0 || sheet.height == 0 {
            return Err("empty contact sheet".to_owned());
        }
        Ok(())
    }
}
