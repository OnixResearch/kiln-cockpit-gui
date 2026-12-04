//! PNG chunk framing and background color conversion helpers for the raster probe.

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
    let len_u32 = u32::try_from(data.len()).unwrap_or(u32::MAX);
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
