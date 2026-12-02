//! Test-only Catppuccin ANSI SGR color table and style-state decoder.

/// 24-bit sRGB color produced by the pure ANSI SGR parser.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnsiRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[cfg(test)]
impl AnsiRgb {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Catppuccin Mocha 16-color ANSI palette matching Herdr's dark terminal aesthetic.
#[cfg(test)]
const CATPPUCCIN_ANSI_16: [AnsiRgb; 16] = [
    AnsiRgb::new(69, 71, 90),
    AnsiRgb::new(243, 139, 168),
    AnsiRgb::new(166, 227, 161),
    AnsiRgb::new(249, 226, 175),
    AnsiRgb::new(137, 180, 250),
    AnsiRgb::new(203, 166, 247),
    AnsiRgb::new(148, 226, 213),
    AnsiRgb::new(166, 173, 200),
    AnsiRgb::new(108, 112, 134),
    AnsiRgb::new(243, 119, 153),
    AnsiRgb::new(137, 216, 139),
    AnsiRgb::new(235, 211, 145),
    AnsiRgb::new(116, 168, 252),
    AnsiRgb::new(245, 194, 231),
    AnsiRgb::new(107, 215, 202),
    AnsiRgb::new(205, 214, 244),
];

#[cfg(test)]
const XTERM_CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
#[cfg(test)]
pub(super) const MAX_CSI_SEQUENCE_CHARS: usize = 256;
#[cfg(test)]
pub(super) const MAX_OSC_SEQUENCE_CHARS: usize = 8_192;

/// One styled run of visible text parsed from an ANSI terminal capture stream.
#[cfg(test)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StyledSpan {
    pub text: String,
    pub fg: Option<AnsiRgb>,
    pub bg: Option<AnsiRgb>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct AnsiStyleState {
    pub(super) fg: Option<AnsiRgb>,
    pub(super) bg: Option<AnsiRgb>,
    pub(super) bold: bool,
    pub(super) dim: bool,
    pub(super) italic: bool,
}

#[cfg(test)]
impl AnsiStyleState {
    pub(super) fn reset(&mut self) {
        *self = Self {
            fg: None,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
        };
    }
}

#[cfg(test)]
#[must_use]
fn ansi_color_256(index: u8) -> AnsiRgb {
    if let Some(base) = CATPPUCCIN_ANSI_16.get(usize::from(index)) {
        return *base;
    }
    if index < 232 {
        let cube = index.saturating_sub(16);
        let r_idx = usize::from(cube / 36);
        let g_idx = usize::from((cube % 36) / 6);
        let b_idx = usize::from(cube % 6);
        return AnsiRgb::new(
            XTERM_CUBE_LEVELS.get(r_idx).copied().unwrap_or(0),
            XTERM_CUBE_LEVELS.get(g_idx).copied().unwrap_or(0),
            XTERM_CUBE_LEVELS.get(b_idx).copied().unwrap_or(0),
        );
    }
    let level = index
        .saturating_sub(232)
        .saturating_mul(10)
        .saturating_add(8);
    AnsiRgb::new(level, level, level)
}

#[cfg(test)]
fn parse_u8_param(raw: Option<&str>) -> Option<u8> {
    raw.and_then(|s| s.parse::<u16>().ok())
        .map(|v| u8::try_from(v.min(255)).unwrap_or(255))
}

#[cfg(test)]
fn set_ansi_color(style: &mut AnsiStyleState, is_fg: bool, color: AnsiRgb) {
    if is_fg {
        style.fg = Some(color);
    } else {
        style.bg = Some(color);
    }
}

#[cfg(test)]
fn apply_colon_extended_color(part: &str, style: &mut AnsiStyleState) {
    let mut sub = part.split(':');
    let Some(lead) = sub.next() else {
        return;
    };
    let is_fg = match lead {
        "38" => true,
        "48" => false,
        _ => return,
    };
    let Some(mode) = sub.next() else {
        return;
    };
    let resolved = match mode {
        "5" => parse_u8_param(sub.next()).map(ansi_color_256),
        "2" => {
            let rest: Vec<&str> = sub.collect();
            let (r, g, b) = if rest.len() >= 4 {
                (
                    parse_u8_param(rest.get(1).copied()),
                    parse_u8_param(rest.get(2).copied()),
                    parse_u8_param(rest.get(3).copied()),
                )
            } else {
                (
                    parse_u8_param(rest.first().copied()),
                    parse_u8_param(rest.get(1).copied()),
                    parse_u8_param(rest.get(2).copied()),
                )
            };
            match (r, g, b) {
                (Some(r), Some(g), Some(b)) => Some(AnsiRgb::new(r, g, b)),
                _ => None,
            }
        }
        _ => None,
    };
    if let Some(color) = resolved {
        set_ansi_color(style, is_fg, color);
    }
}

#[cfg(test)]
fn apply_extended_sgr_color<'a>(
    is_fg: bool,
    iter: &mut impl Iterator<Item = &'a str>,
    style: &mut AnsiStyleState,
) -> bool {
    let Some(mode) = iter.next() else {
        return false;
    };
    let resolved = match mode {
        "5" => parse_u8_param(iter.next()).map(ansi_color_256),
        "2" => {
            let r = parse_u8_param(iter.next());
            let g = parse_u8_param(iter.next());
            let b = parse_u8_param(iter.next());
            match (r, g, b) {
                (Some(r), Some(g), Some(b)) => Some(AnsiRgb::new(r, g, b)),
                _ => None,
            }
        }
        _ => None,
    };
    if let Some(color) = resolved {
        set_ansi_color(style, is_fg, color);
    }
    true
}

#[cfg(test)]
pub(super) fn apply_sgr_params(params: &str, style: &mut AnsiStyleState) {
    if params.is_empty() {
        style.reset();
        return;
    }
    let mut iter = params.split(';');
    for _ in 0..MAX_CSI_SEQUENCE_CHARS {
        let Some(part) = iter.next() else {
            break;
        };
        if part.contains(':') {
            apply_colon_extended_color(part, style);
            continue;
        }
        let code = if part.is_empty() {
            0u16
        } else if let Ok(v) = part.parse::<u16>() {
            v
        } else {
            continue;
        };
        match code {
            0 => style.reset(),
            1 => style.bold = true,
            2 => style.dim = true,
            3 => style.italic = true,
            22 => {
                style.bold = false;
                style.dim = false;
            }
            23 => style.italic = false,
            30..=37 => style.fg = CATPPUCCIN_ANSI_16.get(usize::from(code - 30)).copied(),
            39 => style.fg = None,
            40..=47 => style.bg = CATPPUCCIN_ANSI_16.get(usize::from(code - 40)).copied(),
            49 => style.bg = None,
            90..=97 => style.fg = CATPPUCCIN_ANSI_16.get(usize::from(code - 90 + 8)).copied(),
            100..=107 => style.bg = CATPPUCCIN_ANSI_16.get(usize::from(code - 100 + 8)).copied(),
            38 | 48 if !apply_extended_sgr_color(code == 38, &mut iter, style) => break,
            _ => {}
        }
    }
}
