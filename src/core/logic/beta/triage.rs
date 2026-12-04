//! Attempt and Herdr pane filter matching predicates.

/// Returns `true` when an [`crate::core::AttemptRow`] matches the live cockpit filter query.
#[must_use]
pub fn attempt_matches_filter(filter: &str, attempt: &crate::core::AttemptRow) -> bool {
    let trimmed = filter.trim();
    if trimmed.is_empty() {
        return true;
    }
    crate::core::matches_filter(trimmed, &attempt.repository)
        || crate::core::matches_filter(trimmed, &attempt.machine)
        || crate::core::matches_filter(trimmed, &attempt.agent_name)
        || crate::core::matches_filter(trimmed, &attempt.kind)
        || crate::core::matches_filter(trimmed, &attempt.phase)
        || crate::core::matches_filter(trimmed, &attempt.attempt_id)
        || attempt
            .pane_id
            .as_deref()
            .is_some_and(|p| crate::core::matches_filter(trimmed, p))
        || attempt
            .workspace_id
            .as_deref()
            .is_some_and(|w| crate::core::matches_filter(trimmed, w))
}

/// Returns `true` when a Herdr pane (plus its optional rich metadata and linked attempt)
/// matches the View 2 filter query across `workspace_id`, `tab_id`, `agent`, `agent_status`
/// (`blocked`/`working`/`done`/`idle`/`shell`), `cwd`, `terminal_title_stripped`, and attempt fields.
#[must_use]
pub fn pane_item_matches_filter(
    filter: &str,
    pane: &crate::core::PaneRow,
    meta: Option<&crate::core::HerdrPaneMeta>,
    attempt: Option<&crate::core::AttemptRow>,
) -> bool {
    let trimmed = filter.trim();
    if trimmed.is_empty() {
        return true;
    }
    if crate::core::matches_filter(trimmed, &pane.machine)
        || crate::core::matches_filter(trimmed, &pane.pane_id)
        || crate::core::matches_filter(trimmed, &pane.title)
        || crate::core::matches_filter(trimmed, &pane.command)
    {
        return true;
    }
    if let Some(m) = meta
        && pane_meta_matches_filter(trimmed, m)
    {
        return true;
    }
    attempt.is_some_and(|a| attempt_matches_filter(trimmed, a))
}

fn pane_meta_matches_filter(trimmed: &str, m: &crate::core::HerdrPaneMeta) -> bool {
    let status_tok = crate::core::herdr_status_filter_token(m.agent_status.as_deref(), m.seen);
    crate::core::matches_filter(trimmed, &m.workspace_id)
        || crate::core::matches_filter(trimmed, &m.tab_id)
        || crate::core::matches_filter(trimmed, status_tok)
        || m.agent_status
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.agent
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.name
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.pane_label
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.cwd
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.foreground_cwd
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.terminal_title
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.terminal_title_stripped
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.status_kind
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.status_msg
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.foreground_cmd
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.backend
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
        || m.resume_program
            .as_deref()
            .is_some_and(|v| crate::core::matches_filter(trimmed, v))
}

pub(super) fn pane_matches_attempt_agent_name(
    attempt: &crate::core::AttemptRow,
    pane: &crate::core::PaneRow,
    meta: Option<&crate::core::HerdrPaneMeta>,
) -> bool {
    let name = attempt.agent_name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("agent") {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    let contains_name = |haystack: &str| haystack.to_ascii_lowercase().contains(&lower);
    if contains_name(&pane.title) || contains_name(&pane.pane_id) {
        return true;
    }
    let Some(m) = meta else {
        return false;
    };
    m.name.as_deref().is_some_and(contains_name)
        || m.pane_label.as_deref().is_some_and(contains_name)
        || m.terminal_title_stripped
            .as_deref()
            .is_some_and(contains_name)
        || m.terminal_title.as_deref().is_some_and(contains_name)
}
