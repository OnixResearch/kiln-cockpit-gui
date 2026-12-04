//! Herdr status classification, path shortening, attempt activity, and pane subtitles.

/// Attention-priority sort rank matching Herdr's agent sidebar:
/// `blocked/error (0) -> working (1) -> done (2) -> idle (3) -> shell (4)`.
#[must_use]
pub fn herdr_attention_rank(status: Option<&str>, seen: bool) -> u8 {
    match normalized_herdr_status(status, seen) {
        HerdrStatusKind::Blocked | HerdrStatusKind::Error => 0,
        HerdrStatusKind::Working => 1,
        HerdrStatusKind::Done => 2,
        HerdrStatusKind::Idle => 3,
        HerdrStatusKind::Shell => 4,
    }
}

/// Lowercase canonical filter keyword for a Herdr pane's status.
#[must_use]
pub fn herdr_status_filter_token(status: Option<&str>, seen: bool) -> &'static str {
    match normalized_herdr_status(status, seen) {
        HerdrStatusKind::Blocked => "blocked",
        HerdrStatusKind::Error => "error",
        HerdrStatusKind::Working => "working",
        HerdrStatusKind::Done => "done",
        HerdrStatusKind::Idle => "idle",
        HerdrStatusKind::Shell => "shell",
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum HerdrStatusKind {
    Blocked,
    Error,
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
        "error" | "failed" => HerdrStatusKind::Error,
        "working" | "running" => HerdrStatusKind::Working,
        "done" => HerdrStatusKind::Done,
        "idle" if seen => HerdrStatusKind::Idle,
        "idle" => HerdrStatusKind::Done,
        _ => HerdrStatusKind::Shell,
    }
}

/// Short uppercase tag for OSC 7501 `status.kind` (`permission`, `question`, `auth`).
#[must_use]
pub fn short_status_kind_tag(kind: &str) -> &'static str {
    match kind.trim().to_ascii_lowercase().as_str() {
        "permission" | "perm" => "PERM",
        "question" | "ask" => "ASK",
        "auth" | "login" => "AUTH",
        _ => "WAIT",
    }
}

/// Format a rich status badge label + semantic tone combining OSC 7501 `state`,
/// blocked sub-kind (`PERM`/`ASK`/`AUTH`), and optional `progress` percentage.
#[must_use]
pub fn format_herdr_status_badge(
    meta: Option<&crate::core::HerdrPaneMeta>,
) -> (String, kiln_ui_core::identity::SignalTone) {
    let status = meta.and_then(|m| m.agent_status.as_deref());
    let seen = meta.is_none_or(|m| m.seen);
    let (base, tone) = super::portal::classify_herdr_pane_badge(status, seen);
    let Some(m) = meta else {
        return (base.to_owned(), tone);
    };
    if base == "BLOCKED"
        && let Some(kind) = m.status_kind.as_deref().filter(|s| !s.trim().is_empty())
    {
        return (format!("BLOCKED · {}", short_status_kind_tag(kind)), tone);
    }
    if let Some(pct) = m.status_progress
        && base == "WORKING"
    {
        return (format!("WORKING · {}%", pct.min(100)), tone);
    }
    (base.to_owned(), tone)
}

/// Format elapsed duration since `status_ms` relative to `now_ms` (pure & deterministic).
#[must_use]
pub fn format_herdr_elapsed_age(status_ms: u64, now_ms: u64) -> String {
    let secs = now_ms.saturating_sub(status_ms) / 1_000;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3_600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3_600)
    } else {
        format!("{}d", secs / 86_400)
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
    let mut parts: Vec<String> = Vec::with_capacity(6);
    if let Some(msg) = m
        .status_msg
        .as_deref()
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
    {
        parts.push(msg);
    }
    if let Some(title) = pick_herdr_title(m, fallback_title)
        && !parts.iter().any(|existing| existing == &title)
    {
        parts.push(title);
    }
    if let Some(agent) = pick_herdr_agent(m, fallback_cmd)
        && !parts.iter().any(|existing| existing == &agent)
    {
        parts.push(agent);
    }
    if let Some(fg) = m
        .foreground_cmd
        .as_deref()
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty() && s != "?")
        && !parts.iter().any(|existing| existing.eq_ignore_ascii_case(&fg))
    {
        parts.push(format!("[{fg}]"));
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
