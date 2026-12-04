//! VT keystroke mapping, endpoint labels, ID abbreviation, attempt prompts, and pane capture subpaths.

/// Target HTTP window operation derived from raw VT/ANSI terminal key bytes
/// when forwarding interactive keystrokes over CoordinatorStream or HttpSnapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WindowKeyOrText {
    Interrupt,
    Keys(Vec<String>),
    SendText(String),
}

/// Map VT/ANSI keystroke bytes produced by `encode_iced_key_to_vt` into a
/// validated Herdr HTTP window operation (supporting Space, Ctrl+A..Z, navigation,
/// function keys, and printable UTF-8 text without failing empty-text trimming).
#[must_use]
pub fn map_vt_bytes_to_window_op(bytes: &[u8]) -> Option<WindowKeyOrText> {
    if bytes == b"\x03" {
        return Some(WindowKeyOrText::Interrupt);
    }
    if bytes == b" " {
        return Some(WindowKeyOrText::Keys(vec!["Space".to_owned()]));
    }
    if bytes.len() == 1
        && let Some(&b) = bytes.first()
        && (0x01..=0x1a).contains(&b)
    {
        let key_token = match b {
            0x08 => "BSpace".to_owned(),
            0x09 => "Tab".to_owned(),
            0x0a | 0x0d => "Enter".to_owned(),
            other => {
                let letter = char::from(b'a'.saturating_add(other.saturating_sub(1)));
                format!("C-{letter}")
            }
        };
        return Some(WindowKeyOrText::Keys(vec![key_token]));
    }
    let named = match bytes {
        b"\r" | b"\n" => Some("Enter"),
        b"\x7f" | b"\x08" => Some("BSpace"),
        b"\t" => Some("Tab"),
        b"\x1b[Z" => Some("BTab"),
        b"\x1b" => Some("Escape"),
        b"\x1b[A" => Some("Up"),
        b"\x1b[B" => Some("Down"),
        b"\x1b[C" => Some("Right"),
        b"\x1b[D" => Some("Left"),
        b"\x1b[H" => Some("Home"),
        b"\x1b[F" => Some("End"),
        b"\x1b[2~" => Some("IC"),
        b"\x1b[3~" => Some("DC"),
        b"\x1b[5~" => Some("PPage"),
        b"\x1b[6~" => Some("NPage"),
        _ => None,
    };
    if let Some(token) = named {
        return Some(WindowKeyOrText::Keys(vec![token.to_owned()]));
    }
    if let Ok(text_str) = std::str::from_utf8(bytes)
        && !text_str.is_empty()
        && !text_str.chars().any(char::is_control)
    {
        return Some(WindowKeyOrText::SendText(text_str.to_owned()));
    }
    None
}

/// Format a compact, truthful sidebar endpoint label for local, default remote, or custom `--url`.
#[must_use]
pub fn format_endpoint_label(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed == crate::core::DEFAULT_LOCAL_URL {
        return "LOCAL :8095".to_owned();
    }
    if trimmed == crate::core::DEFAULT_REMOTE_URL {
        return "KILN.BLR.DEV".to_owned();
    }
    let stripped = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let authority = stripped.split('/').next().unwrap_or(stripped);
    abbreviate_id(&authority.to_uppercase(), 20)
}

/// Abbreviate a long hex/slug identifier cleanly for single-line badges and headers.
#[must_use]
pub(crate) fn abbreviate_id(raw: &str, max_chars: usize) -> String {
    let clean = crate::core::schema::clean_inline_text(raw);
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = clean.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// Validate and normalize an operator attempt prompt (`POST /v1/attempts/{id}/prompt`).
pub fn normalize_attempt_prompt(raw: &str) -> Result<String, String> {
    if raw
        .chars()
        .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
    {
        return Err("prompt message contains disallowed control characters".to_owned());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("prompt message must not be empty".to_owned());
    }
    if trimmed.len() > crate::core::MAX_ATTEMPT_PROMPT_BYTES {
        return Err(format!(
            "prompt message exceeds {} bytes",
            crate::core::MAX_ATTEMPT_PROMPT_BYTES
        ));
    }
    Ok(trimmed.to_owned())
}

/// Build the exact wire JSON payload for `POST /v1/attempts/{id}/prompt` (`{"text": ...}`).
pub fn build_attempt_prompt_payload(raw: &str) -> Result<serde_json::Value, String> {
    let text = normalize_attempt_prompt(raw)?;
    Ok(serde_json::json!({ "text": text }))
}

/// Build the validated subpath + query for `POST {prefix}/machines/{machine}/windows/{pane}/capture?lines=<n>`.
/// `kiln-fleet` requires an empty `{}` JSON body and reads `lines` strictly from the query string.
pub fn build_pane_capture_subpath(
    machine: &str,
    pane_id: &str,
    lines: u16,
) -> Result<String, String> {
    let (m, p, clamped_lines) = validate_pane_capture_args(machine, pane_id, lines)?;
    Ok(format!(
        "/machines/{m}/windows/{p}/capture?lines={clamped_lines}"
    ))
}

/// Build the validated subpath + query for ANSI visible capture:
/// `POST {prefix}/machines/{machine}/windows/{pane}/capture?lines=<n>&format=ansi&source=visible`.
pub fn build_pane_capture_ansi_subpath(
    machine: &str,
    pane_id: &str,
    lines: u16,
) -> Result<String, String> {
    let (m, p, clamped_lines) = validate_pane_capture_args(machine, pane_id, lines)?;
    Ok(format!(
        "/machines/{m}/windows/{p}/capture?lines={clamped_lines}&format=ansi&source=visible"
    ))
}

fn validate_pane_capture_args(
    machine: &str,
    pane_id: &str,
    lines: u16,
) -> Result<
    (
        kiln_fleet_core::wire_types::MachineLabel,
        kiln_fleet_core::wire_types::PaneHandle,
        u16,
    ),
    String,
> {
    let m = kiln_fleet_core::wire_types::MachineLabel::parse(machine.trim())?;
    let p = kiln_fleet_core::wire_types::PaneHandle::parse(pane_id.trim())?;
    Ok((m, p, lines.clamp(1, crate::core::MAX_PANE_CAPTURE_LINES)))
}

/// Format a clean subtitle for a Herdr pane row without emitting empty `" — "` separators.
#[must_use]
pub fn format_pane_subtitle(command: &str, title: &str) -> String {
    let cmd = crate::core::schema::clean_inline_text(command);
    let ttl = crate::core::schema::clean_inline_text(title);
    let cmd_opt = (!cmd.is_empty() && cmd != "?").then_some(cmd);
    let ttl_opt = (!ttl.is_empty() && ttl != "?").then_some(ttl);
    match (cmd_opt, ttl_opt) {
        (Some(c), Some(t)) if c == t => c,
        (Some(c), Some(t)) => format!("{c}  —  {t}"),
        (Some(c), None) => c,
        (None, Some(t)) => t,
        (None, None) => "Observed Herdr pane (click CAPTURE for live output)".to_owned(),
    }
}

/// Classify a Herdr pane's `(agent_status, seen)` pair into Herdr app's exact 5-state
/// status dot/label and semantic tone.
#[must_use]
pub fn classify_herdr_pane_badge(
    status: Option<&str>,
    seen: bool,
) -> (&'static str, kiln_ui_core::identity::SignalTone) {
    match super::glyph::normalized_herdr_status(status, seen) {
        super::glyph::HerdrStatusKind::Blocked => {
            ("BLOCKED", kiln_ui_core::identity::SignalTone::Danger)
        }
        super::glyph::HerdrStatusKind::Error => {
            ("ERROR", kiln_ui_core::identity::SignalTone::Danger)
        }
        super::glyph::HerdrStatusKind::Working => {
            ("WORKING", kiln_ui_core::identity::SignalTone::Warning)
        }
        super::glyph::HerdrStatusKind::Done => ("DONE", kiln_ui_core::identity::SignalTone::Info),
        super::glyph::HerdrStatusKind::Idle => {
            ("IDLE", kiln_ui_core::identity::SignalTone::Success)
        }
        super::glyph::HerdrStatusKind::Shell => {
            ("SHELL", kiln_ui_core::identity::SignalTone::Queued)
        }
    }
}
