//! Browser hash routes (`#/machines/<host>`, `#/slurm/job/<id>#L120-140`, …) and the
//! browser-safe web keymap with `g`-prefixed tab chords.

/// Window in which a pending `g` chord accepts its second key.
pub const CHORD_TIMEOUT_MS: u64 = 1_200;
/// Second keys of `g` chords and the tab each one jumps to.
pub const CHORD_BINDINGS: [(&str, crate::core::CockpitTab); 10] = [
    ("f", crate::core::CockpitTab::Factory),
    ("m", crate::core::CockpitTab::Machines),
    ("i", crate::core::CockpitTab::Inbox),
    ("c", crate::core::CockpitTab::Claims),
    ("w", crate::core::CockpitTab::Work),
    ("q", crate::core::CockpitTab::MergeQueue),
    ("p", crate::core::CockpitTab::Panes),
    ("a", crate::core::CockpitTab::Cairn),
    ("e", crate::core::CockpitTab::Editor),
    ("v", crate::core::CockpitTab::Egglog),
];
const MAX_HASH_BYTES: usize = 2_048;
const MAX_SEGMENT_BYTES: usize = 512;

/// Deep-linkable cockpit location parsed from or formatted into `window.location.hash`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HashRoute {
    pub tab: crate::core::CockpitTab,
    pub host: Option<String>,
    pub cairn: Option<(String, String)>,
    pub slurm_job: Option<String>,
    /// Inclusive 1-based log line range (`#L120-140`), only with `slurm_job`.
    pub log_lines: Option<(u32, u32)>,
}

impl HashRoute {
    /// Route selecting `tab` with no inspected entity.
    #[must_use]
    pub const fn for_tab(tab: crate::core::CockpitTab) -> Self {
        Self {
            tab,
            host: None,
            cairn: None,
            slurm_job: None,
            log_lines: None,
        }
    }
}

/// Hash slug: the tab's canonical id with `_` spelled `-` (`merge_queue` → `merge-queue`).
fn tab_slug(tab: crate::core::CockpitTab) -> String {
    tab.as_str().replace('_', "-")
}

/// Inverse of [`tab_slug`]; also accepts the CLI aliases of [`crate::core::CockpitTab::parse`].
fn tab_from_slug(slug: &str) -> Option<crate::core::CockpitTab> {
    crate::core::CockpitTab::parse(slug).ok()
}

const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn decode_segment(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.len() > MAX_SEGMENT_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut bytes = raw.bytes();
    for _ in 0..raw.len() {
        let Some(byte) = bytes.next() else {
            break;
        };
        if byte == b'%' {
            let hi = hex_value(bytes.next()?)?;
            let lo = hex_value(bytes.next()?)?;
            out.push(hi.wrapping_mul(16).wrapping_add(lo));
        } else {
            out.push(byte);
        }
    }
    let text = String::from_utf8(out).ok()?;
    (!text.trim().is_empty() && !text.chars().any(char::is_control)).then_some(text)
}

fn encode_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().saturating_mul(3));
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            for nibble in [byte >> 4, byte & 0x0F] {
                let digit = char::from_digit(u32::from(nibble), 16).unwrap_or('0');
                out.push(digit.to_ascii_uppercase());
            }
        }
    }
    out
}

fn parse_line_fragment(fragment: &str) -> Option<(u32, u32)> {
    let body = fragment.strip_prefix('L')?;
    let (start_raw, end_raw) = body.split_once('-').unwrap_or((body, body));
    let start = start_raw.parse::<u32>().ok()?;
    let end = end_raw
        .strip_prefix('L')
        .unwrap_or(end_raw)
        .parse::<u32>()
        .ok()?;
    (start >= 1 && end >= start).then_some((start, end))
}

fn route_for_segments(segments: &[&str]) -> Option<HashRoute> {
    let tab_route = HashRoute::for_tab;
    Some(match segments {
        [] => tab_route(crate::core::CockpitTab::Machines),
        ["machines", host] => HashRoute {
            host: Some(decode_segment(host)?),
            ..tab_route(crate::core::CockpitTab::Machines)
        },
        ["cairn", repo, change] => HashRoute {
            cairn: Some((decode_segment(repo)?, decode_segment(change)?)),
            ..tab_route(crate::core::CockpitTab::Cairn)
        },
        ["cairn", owner, repo, change] => HashRoute {
            cairn: Some((
                format!("{}/{}", decode_segment(owner)?, decode_segment(repo)?),
                decode_segment(change)?,
            )),
            ..tab_route(crate::core::CockpitTab::Cairn)
        },
        ["slurm"] => tab_route(crate::core::CockpitTab::Work),
        ["slurm", "job", job] => HashRoute {
            slurm_job: Some(decode_segment(job)?),
            ..tab_route(crate::core::CockpitTab::Work)
        },
        [slug] => tab_route(tab_from_slug(slug)?),
        _ => return None,
    })
}

/// Parse a hash route (`#/machines/<host>`, `#/cairn/<repo>/<change>`,
/// `#/slurm/job/<id>#L120-140`, …). Returns `None` for unknown or malformed routes.
#[must_use]
pub fn parse_route(raw: &str) -> Option<HashRoute> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_HASH_BYTES {
        return None;
    }
    let body = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let body = body.strip_prefix('/').unwrap_or(body);
    let (path, fragment) = body
        .split_once('#')
        .map_or((body, None), |(p, f)| (p, Some(f)));
    let path = path.trim_end_matches('/');
    let segments: Vec<&str> = if path.is_empty() {
        Vec::new()
    } else {
        path.split('/').collect()
    };
    let log_lines = match fragment {
        Some(raw_fragment) => Some(parse_line_fragment(raw_fragment)?),
        None => None,
    };
    let route = route_for_segments(&segments)?;
    if log_lines.is_some() && route.slurm_job.is_none() {
        return None;
    }
    Some(HashRoute { log_lines, ..route })
}

/// Format a [`HashRoute`] as its canonical hash route; entities that do not belong to
/// the route's tab are ignored.
#[must_use]
pub fn format_route(route: &HashRoute) -> String {
    match (route.tab, &route.host, &route.cairn, &route.slurm_job) {
        (crate::core::CockpitTab::Machines, Some(host), _, _) => {
            format!("#/machines/{}", encode_segment(host))
        }
        (crate::core::CockpitTab::Cairn, _, Some((repo, change)), _) => format!(
            "#/cairn/{}/{}",
            encode_segment(repo),
            encode_segment(change)
        ),
        (crate::core::CockpitTab::Work, _, _, Some(job)) => {
            let base = format!("#/slurm/job/{}", encode_segment(job));
            match route.log_lines {
                Some((start, end)) if start == end => format!("{base}#L{start}"),
                Some((start, end)) => format!("{base}#L{start}-{end}"),
                None => base,
            }
        }
        (tab, ..) => format!("#/{}", tab_slug(tab)),
    }
}

/// Pending `g` chord state; `since_ms` records when `g` was pressed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct KeyChordState {
    pub since_ms: Option<u64>,
}

/// One browser `KeyboardEvent` as seen by the pure keymap.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WebKeyEvent<'a> {
    /// `KeyboardEvent.key` (`"g"`, `"?"`, `"Escape"`, …).
    pub key: &'a str,
    /// `ctrlKey || metaKey`.
    pub ctrl_or_cmd: bool,
    pub alt: bool,
    pub shift: bool,
    pub now_ms: u64,
    /// A text input currently owns keyboard focus.
    pub text_input_focused: bool,
}

/// Cockpit intent resolved from one browser `KeyboardEvent`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyIntent {
    OpenPalette,
    ToggleHelp,
    FocusFilter,
    JumpTab(crate::core::CockpitTab),
    Escape,
    None,
}

/// Resolve a browser key event into a [`KeyIntent`].
///
/// Browser-safe: `Ctrl`/`Cmd`/`Alt` shortcuts other than `Ctrl/Cmd+K` and
/// `Ctrl/Cmd+Shift+P` stay with the browser, and a focused text input only honours
/// `Escape` and the palette shortcut. `g` followed within [`CHORD_TIMEOUT_MS`] by a
/// [`CHORD_BINDINGS`] key jumps to that tab; any other key cancels the chord.
pub fn resolve_web_key_intent(state: &mut KeyChordState, event: &WebKeyEvent<'_>) -> KeyIntent {
    let now_ms = event.now_ms;
    let is_pending = state
        .since_ms
        .take()
        .is_some_and(|since| now_ms >= since && now_ms - since <= CHORD_TIMEOUT_MS);
    if event.key == "Escape" {
        return KeyIntent::Escape;
    }
    let lower = event.key.to_ascii_lowercase();
    if event.ctrl_or_cmd && !event.alt && (lower == "k" || (event.shift && lower == "p")) {
        return KeyIntent::OpenPalette;
    }
    if event.text_input_focused || event.ctrl_or_cmd || event.alt {
        return KeyIntent::None;
    }
    if is_pending {
        return CHORD_BINDINGS
            .iter()
            .find(|(chord_key, _)| *chord_key == event.key)
            .map_or(KeyIntent::None, |(_, tab)| KeyIntent::JumpTab(*tab));
    }
    match event.key {
        "g" => {
            state.since_ms = Some(now_ms);
            KeyIntent::None
        }
        "?" => KeyIntent::ToggleHelp,
        "/" if event.shift => KeyIntent::ToggleHelp,
        "/" => KeyIntent::FocusFilter,
        _ => KeyIntent::None,
    }
}
