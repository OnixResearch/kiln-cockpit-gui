//! Test-only ANSI SGR stream line parser.

#[cfg(test)]
const MAX_ANSI_PARSED_LINES: usize = 10_000;

#[cfg(test)]
struct StyledLineBuffer {
    spans: Vec<super::brush::StyledSpan>,
}

#[cfg(test)]
impl StyledLineBuffer {
    fn new() -> Self {
        Self { spans: Vec::new() }
    }

    fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    fn take_spans(&mut self) -> Vec<super::brush::StyledSpan> {
        std::mem::take(&mut self.spans)
    }

    fn push_char(&mut self, style: super::brush::AnsiStyleState, ch: char) {
        if let Some(last) = self.spans.last_mut()
            && last.fg == style.fg
            && last.bg == style.bg
            && last.bold == style.bold
            && last.dim == style.dim
            && last.italic == style.italic
        {
            last.text.push(ch);
            return;
        }
        let mut text = String::new();
        text.push(ch);
        self.spans.push(super::brush::StyledSpan {
            text,
            fg: style.fg,
            bg: style.bg,
            bold: style.bold,
            dim: style.dim,
            italic: style.italic,
        });
    }
}

#[cfg(test)]
fn consume_osc_or_st_string<I: Iterator<Item = char>>(iter: &mut std::iter::Peekable<I>) {
    for _ in 0..super::brush::MAX_OSC_SEQUENCE_CHARS {
        let Some(ch) = iter.next() else {
            break;
        };
        if ch == '\x07' {
            break;
        }
        if ch == '\x1b' && iter.peek().copied() == Some('\\') {
            let _consumed = iter.next();
            break;
        }
    }
}

#[cfg(test)]
fn consume_escape_sequence<I: Iterator<Item = char>>(
    chars: &mut std::iter::Peekable<I>,
    style: &mut super::brush::AnsiStyleState,
) {
    match chars.peek().copied() {
        Some('[') => {
            if chars.next().is_none() {
                return;
            }
            let mut params = String::with_capacity(32);
            let mut final_byte = None;
            for _ in 0..super::brush::MAX_CSI_SEQUENCE_CHARS {
                let Some(c) = chars.next() else {
                    break;
                };
                let code = c as u32;
                if (0x40..=0x7E).contains(&code) {
                    final_byte = Some(c);
                    break;
                }
                params.push(c);
            }
            if final_byte == Some('m') {
                super::brush::apply_sgr_params(&params, style);
            }
        }
        Some(']' | 'P' | 'X' | '^' | '_') => {
            if chars.next().is_some() {
                consume_osc_or_st_string(chars);
            }
        }
        Some('(' | ')' | '*' | '+') => {
            let _first = chars.next();
            let _second = chars.next();
        }
        Some(_) => {
            let _consumed = chars.next();
        }
        None => {}
    }
}

/// Pure, panic-free ANSI SGR parser mapping standard 16-color, bright, 256-color,
/// and 24-bit RGB escapes plus bold/dim/italic/reset to Herdr's Catppuccin dark
/// terminal palette while safely stripping all non-SGR control and OSC sequences
/// (including OSC 7501).
#[cfg(test)]
#[must_use]
pub(crate) fn parse_ansi_styled_lines(
    raw: &str,
    max_lines: usize,
) -> Vec<Vec<super::brush::StyledSpan>> {
    if max_lines == 0 {
        return Vec::new();
    }
    let line_cap = max_lines.min(MAX_ANSI_PARSED_LINES);
    let mut lines: Vec<Vec<super::brush::StyledSpan>> = Vec::with_capacity(line_cap.min(64));
    let mut current_line = StyledLineBuffer::new();
    let mut style = super::brush::AnsiStyleState {
        fg: None,
        bg: None,
        bold: false,
        dim: false,
        italic: false,
    };
    let mut chars = raw.chars().peekable();
    let mut has_seen_any = false;

    for _ in 0..raw.len() {
        let Some(ch) = chars.next() else {
            break;
        };
        match ch {
            '\n' => {
                if lines.len() < MAX_ANSI_PARSED_LINES {
                    lines.push(current_line.take_spans());
                }
                has_seen_any = false;
            }
            '\r' => {}
            '\t' => {
                has_seen_any = true;
                for _ in 0..4 {
                    current_line.push_char(style, ' ');
                }
            }
            '\x1b' => consume_escape_sequence(&mut chars, &mut style),
            c if c.is_control() => {}
            printable => {
                has_seen_any = true;
                current_line.push_char(style, printable);
            }
        }
    }

    if (has_seen_any || !current_line.is_empty()) && lines.len() < MAX_ANSI_PARSED_LINES {
        lines.push(current_line.take_spans());
    }

    let drop_count = lines.len().saturating_sub(max_lines);
    lines.into_iter().skip(drop_count).collect()
}
