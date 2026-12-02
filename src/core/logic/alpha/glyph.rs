//! Herdr status classification, path shortening, attempt activity, and pane subtitles.

/// Attention-priority sort rank matching Herdr's agent sidebar:
/// `blocked (0) -> working (1) -> done (2) -> idle (3) -> shell (4)`.
#[must_use]
pub fn herdr_attention_rank(status: Option<&str>, seen: bool) -> u8 {
    match normalized_herdr_status(status, seen) {
        HerdrStatusKind::Blocked => 0,
        HerdrStatusKind::Working => 1,
        HerdrStatusKind::Done => 2,
        HerdrStatusKind::Idle => 3,
        HerdrStatusKind::Shell => 4,
    }
}

/// Lowercase canonical filter keyword for a Herdr pane's 5-state status.
#[must_use]
pub fn herdr_status_filter_token(status: Option<&str>, seen: bool) -> &'static str {
    match normalized_herdr_status(status, seen) {
        HerdrStatusKind::Blocked => "blocked",
        HerdrStatusKind::Working => "working",
        HerdrStatusKind::Done => "done",
        HerdrStatusKind::Idle => "idle",
        HerdrStatusKind::Shell => "shell",
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum HerdrStatusKind {
    Blocked,
    Working,
    Done,
    Idle,
    Shell,
}

pub(super) fn normalized_herdr_status(status: Option<&str>, seen: bool) -> HerdrStatusKind {
    let Some(raw) = status else {
        return HerdrStatusKind::Shell;
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "blocked" | "needs_attention" => HerdrStatusKind::Blocked,
        "working" | "running" => HerdrStatusKind::Working,
        "done" => HerdrStatusKind::Done,
        "idle" if seen => HerdrStatusKind::Idle,
        "idle" => HerdrStatusKind::Done,
        _ => HerdrStatusKind::Shell,
    }
}

/// Shorten a filesystem path for compact Herdr pane subtitles (`/home/user/...` -> `~/...`).
#[must_use]
pub fn shorten_display_path(raw: &str) -> String {
    let clean = crate::core::schema::clean_inline_text(raw);
    if clean.is_empty() {
        return String::new();
    }
    let home_short = if let Some(rest) = clean.strip_prefix("/home/") {
        rest.split_once('/')
            .map_or_else(|| "~".to_owned(), |(_, tail)| format!("~/{tail}"))
    } else if let Some(rest) = clean.strip_prefix("/Users/") {
        rest.split_once('/')
            .map_or_else(|| "~".to_owned(), |(_, tail)| format!("~/{tail}"))
    } else {
        clean
    };
    let segments: Vec<&str> = home_short.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() <= 3 {
        return home_short;
    }
    let lead = if home_short.starts_with("~/") {
        "~/…"
    } else {
        "…"
    };
    let tail: Vec<&str> = segments
        .iter()
        .rev()
        .take(2)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{lead}/{}", tail.join("/"))
}

/// Classify an attempt's lifecycle phase string into its semantic [`kiln_ui_core::identity::SignalTone`].
#[must_use]
pub fn classify_attempt_phase_tone(phase: &str) -> kiln_ui_core::identity::SignalTone {
    match phase.trim().to_ascii_lowercase().as_str() {
        "blocked" | "failed" | "error" => kiln_ui_core::identity::SignalTone::Danger,
        "working" | "running" | "executing" => kiln_ui_core::identity::SignalTone::Warning,
        "done" | "completed" | "succeeded" => kiln_ui_core::identity::SignalTone::Success,
        _ => kiln_ui_core::identity::SignalTone::Info,
    }
}

/// Returns `true` when an [`crate::core::AttemptRow`] is still active according to
/// `kiln_fleet_core::wire_types::AttemptLifecycleState` (i.e. not terminal).
/// Preserves backward compatibility when `state` is empty or omitted by older servers.
#[must_use]
pub fn is_attempt_active(attempt: &crate::core::AttemptRow) -> bool {
    !kiln_fleet_core::wire_types::AttemptLifecycleState::from_wire_state(&attempt.state)
        .is_terminal()
}

/// Count active (non-terminal) attempts in a snapshot.
#[must_use]
pub(crate) fn active_attempt_count(attempts: &[crate::core::AttemptRow]) -> usize {
    attempts.iter().filter(|a| is_attempt_active(a)).count()
}

/// Format a rich Herdr pane subtitle combining `terminal_title_stripped` / `pane_label`,
/// shortened `foreground_cwd` / `cwd` (deduplicated against the title/label), `agent`
/// kind, and `UP:N` scrollback indicator.
#[must_use]
pub fn format_herdr_pane_subtitle(
    meta: Option<&crate::core::HerdrPaneMeta>,
    fallback_cmd: &str,
    fallback_title: &str,
) -> String {
    let Some(m) = meta else {
        return super::portal::format_pane_subtitle(fallback_cmd, fallback_title);
    };
    let mut parts: Vec<String> = Vec::with_capacity(4);
    if let Some(title) = pick_herdr_title(m, fallback_title) {
        parts.push(title);
    }
    if let Some(agent) = pick_herdr_agent(m, fallback_cmd)
        && !parts.iter().any(|existing| existing == &agent)
    {
        parts.push(agent);
    }
    if let Some(cwd_raw) = m.foreground_cwd.as_deref().or(m.cwd.as_deref()) {
        let short = shorten_display_path(cwd_raw);
        let cleaned_raw = crate::core::schema::clean_inline_text(cwd_raw);
        if !short.is_empty()
            && !parts
                .iter()
                .any(|existing| existing == &short || existing == &cleaned_raw)
        {
            parts.push(short);
        }
    }
    if let Some(scroll) = &m.scroll
        && scroll.offset_from_bottom > 0
    {
        parts.push(format!("UP:{}", scroll.offset_from_bottom));
    }
    if parts.is_empty() {
        super::portal::format_pane_subtitle(fallback_cmd, fallback_title)
    } else {
        parts.join("  ·  ")
    }
}

fn pick_herdr_title(m: &crate::core::HerdrPaneMeta, fallback_title: &str) -> Option<String> {
    m.terminal_title_stripped
        .as_deref()
        .or(m.pane_label.as_deref())
        .or(m.terminal_title.as_deref())
        .or(m.name.as_deref())
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty() && s != "?")
        .or_else(|| {
            let t = crate::core::schema::clean_inline_text(fallback_title);
            (!t.is_empty() && t != "?").then_some(t)
        })
}

fn pick_herdr_agent(m: &crate::core::HerdrPaneMeta, fallback_cmd: &str) -> Option<String> {
    m.agent
        .as_deref()
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty() && s != "?")
        .or_else(|| {
            let c = crate::core::schema::clean_inline_text(fallback_cmd);
            (!c.is_empty() && c != "?").then_some(c)
        })
}

/// One Herdr pane entry optionally linked to an active Kiln [`crate::core::AttemptRow`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkedPaneItem<'a> {
    pub pane: &'a crate::core::PaneRow,
    pub meta: Option<&'a crate::core::HerdrPaneMeta>,
    pub attempt: Option<&'a crate::core::AttemptRow>,
}

/// Panes grouped by `(machine, workspace_id, tab_id)` and ordered by Herdr attention priority.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HerdrPaneGroup<'a> {
    pub machine: String,
    pub workspace_id: String,
    pub tab_id: String,
    pub items: Vec<LinkedPaneItem<'a>>,
}

/// Complete View 2 model combining linked Attempt+Pane rows, standalone Herdr panes,
/// and any unlinked active attempts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PanesViewModel<'a> {
    pub groups: Vec<HerdrPaneGroup<'a>>,
    pub unlinked_attempts: Vec<&'a crate::core::AttemptRow>,
}
