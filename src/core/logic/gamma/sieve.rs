//! Work queue badge classification, summary counts, filtering, and sorting.

/// Classify a work item into its View 3 status badge label and semantic tone.
#[must_use]
pub fn classify_work_badge(
    w: &crate::core::WorkRow,
    meta: Option<&crate::core::WorkItemMeta>,
) -> (&'static str, kiln_ui_core::identity::SignalTone) {
    if w.blocked {
        ("BLK", kiln_ui_core::identity::SignalTone::Warning)
    } else if meta.is_some_and(|m| m.exhausted) {
        ("EXH", kiln_ui_core::identity::SignalTone::Danger)
    } else if w.interactive {
        ("INT", kiln_ui_core::identity::SignalTone::Success)
    } else {
        ("LAT", kiln_ui_core::identity::SignalTone::Queued)
    }
}

/// Summarize live View 3 Work Queue counts across all listed rows and server totals.
#[must_use]
pub fn summarize_work_queue(
    work: &[crate::core::WorkRow],
    meta: &std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    summary: &crate::core::WorkQueueSummary,
) -> crate::core::WorkQueueCounts {
    let mut fleet_ready = 0usize;
    let mut lattice = 0usize;
    let mut exhausted = 0usize;
    let mut listed_blocked = 0usize;
    for w in work {
        let item_meta = meta.get(&crate::core::work_meta_key(&w.repository, &w.title));
        match classify_work_badge(w, item_meta).0 {
            "BLK" => listed_blocked = listed_blocked.saturating_add(1),
            "EXH" => exhausted = exhausted.saturating_add(1),
            "INT" => fleet_ready = fleet_ready.saturating_add(1),
            _ => lattice = lattice.saturating_add(1),
        }
    }
    let blocked = if let Ok(server_blocked) = usize::try_from(summary.total_blocked) {
        listed_blocked.max(server_blocked)
    } else {
        usize::MAX
    };
    let server_total_u32 = summary.total_ranked.saturating_add(summary.total_blocked);
    let total = if let Ok(reported_total) = usize::try_from(server_total_u32) {
        work.len().max(reported_total)
    } else {
        usize::MAX
    };
    crate::core::WorkQueueCounts {
        total,
        fleet_ready,
        lattice,
        exhausted,
        blocked,
        truncated: summary.truncated,
    }
}

fn format_attempt_count_label(m: &crate::core::WorkItemMeta) -> Option<String> {
    if m.attempt_count == 0 && !m.exhausted {
        return None;
    }
    if let Some(budget) = m.budget_attempts {
        return Some(format!("{}/{budget} attempts", m.attempt_count));
    }
    if m.attempt_count == 1 {
        Some("1 attempt".to_owned())
    } else {
        Some(format!("{} attempts", m.attempt_count))
    }
}

fn format_work_detail_snippet(
    w: &crate::core::WorkRow,
    m: &crate::core::WorkItemMeta,
) -> Option<String> {
    if w.blocked && !m.blocked_reasons.is_empty() {
        return Some(crate::core::abbreviate_id(
            &m.blocked_reasons.join(", "),
            88,
        ));
    }
    if let Some(reason) = &m.deferral_reason {
        let cleaned = crate::core::schema::clean_inline_text(reason);
        if !cleaned.is_empty() {
            return Some(crate::core::abbreviate_id(&cleaned, 96));
        }
    }
    if m.permitted_paths.is_empty() {
        return None;
    }
    let preview: Vec<&str> = m
        .permitted_paths
        .iter()
        .take(3)
        .map(String::as_str)
        .collect();
    let suffix = if m.permitted_paths.len() > 3 {
        ", …"
    } else {
        ""
    };
    Some(crate::core::abbreviate_id(
        &format!("paths: {}{suffix}", preview.join(", ")),
        88,
    ))
}

/// Format concise, safely-bounded secondary metadata for a work item row.
#[must_use]
pub fn format_work_secondary_meta(
    w: &crate::core::WorkRow,
    meta: Option<&crate::core::WorkItemMeta>,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::with_capacity(3);
    if let Some(m) = meta {
        if let Some(attempt_label) = format_attempt_count_label(m) {
            parts.push(attempt_label);
        }
        if !m.source_kind.is_empty() {
            parts.push(crate::core::schema::clean_inline_text(&m.source_kind));
        }
        if let Some(detail) = format_work_detail_snippet(w, m) {
            parts.push(detail);
        }
    } else if !w.blocked && !w.interactive {
        parts.push("work does not permit interactive_agent; left for Lattice".to_owned());
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("  ·  "))
    }
}

/// Returns `true` when `filter` matches a work item's repository, title, status,
/// priority, dispatch target, deferral reason, source kind, or permitted paths.
#[must_use]
pub fn work_matches_filter(
    w: &crate::core::WorkRow,
    meta: Option<&crate::core::WorkItemMeta>,
    filter: &str,
) -> bool {
    let status = if w.blocked {
        "blocked blk"
    } else if meta.is_some_and(|m| m.exhausted) {
        "exhausted exh"
    } else if w.interactive {
        "interactive int fleet"
    } else {
        "lattice lat"
    };
    let prio = format!("p{}", w.priority);
    if crate::core::matches_filter(filter, &w.repository)
        || crate::core::matches_filter(filter, &w.title)
        || crate::core::matches_filter(filter, status)
        || crate::core::matches_filter(filter, &prio)
    {
        return true;
    }
    if let Some(m) = meta {
        return crate::core::matches_filter(filter, &m.work_id)
            || crate::core::matches_filter(filter, &m.dispatch_target)
            || crate::core::matches_filter(filter, &m.source_kind)
            || m.requested_outcome
                .as_deref()
                .is_some_and(|outcome| crate::core::matches_filter(filter, outcome))
            || m.sources
                .iter()
                .any(|src| crate::core::matches_filter(filter, src))
            || m.deferral_reason
                .as_deref()
                .is_some_and(|reason| crate::core::matches_filter(filter, reason))
            || m.permitted_paths
                .iter()
                .any(|path| crate::core::matches_filter(filter, path))
            || m.blocked_reasons
                .iter()
                .any(|reason| crate::core::matches_filter(filter, reason));
    }
    false
}

/// Returns `true` when a work item matches the selected [`crate::core::WorkStatusFilter`] pill.
#[must_use]
pub fn work_status_filter_matches(
    w: &crate::core::WorkRow,
    meta: Option<&crate::core::WorkItemMeta>,
    status_filter: crate::core::WorkStatusFilter,
) -> bool {
    match status_filter {
        crate::core::WorkStatusFilter::All => true,
        crate::core::WorkStatusFilter::FleetReady => classify_work_badge(w, meta).0 == "INT",
        crate::core::WorkStatusFilter::Exhausted => classify_work_badge(w, meta).0 == "EXH",
        crate::core::WorkStatusFilter::Blocked => classify_work_badge(w, meta).0 == "BLK",
        crate::core::WorkStatusFilter::Lattice => classify_work_badge(w, meta).0 == "LAT",
    }
}

/// Summarize unique repositories across listed work items, ordered by count descending
/// (then repository name ascending).
#[must_use]
pub(crate) fn summarize_work_repos(work: &[crate::core::WorkRow]) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for w in work {
        let repo = w.repository.trim();
        if repo.is_empty() {
            continue;
        }
        *counts.entry(repo.to_owned()).or_insert(0) += 1;
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

fn work_state_sort_rank(w: &crate::core::WorkRow, meta: Option<&crate::core::WorkItemMeta>) -> u8 {
    match classify_work_badge(w, meta).0 {
        "INT" => 0,
        "EXH" => 1,
        "BLK" => 2,
        _ => 3,
    }
}

/// Filter and sort queued work items using View 3 status pills, optional repository chip,
/// global text filter, and sort mode.
#[must_use]
pub fn filter_and_sort_work<'a>(
    work: &'a [crate::core::WorkRow],
    meta: &std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    query: &crate::core::WorkFilterQuery<'_>,
) -> Vec<&'a crate::core::WorkRow> {
    let repo_chip = query.repo_filter.map(str::trim).filter(|r| !r.is_empty());
    let mut filtered: Vec<&'a crate::core::WorkRow> = work
        .iter()
        .filter(|w| {
            if let Some(repo) = repo_chip
                && w.repository != repo
            {
                return false;
            }
            let item_meta = meta.get(&crate::core::work_meta_key(&w.repository, &w.title));
            work_status_filter_matches(w, item_meta, query.status_filter)
                && work_matches_filter(w, item_meta, query.text_filter)
        })
        .collect();

    filtered.sort_by(|left, right| {
        let left_meta = meta.get(&crate::core::work_meta_key(&left.repository, &left.title));
        let right_meta = meta.get(&crate::core::work_meta_key(&right.repository, &right.title));
        match query.sort_mode {
            crate::core::WorkSortMode::Priority => right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.repository.cmp(&right.repository))
                .then_with(|| left.title.cmp(&right.title)),
            crate::core::WorkSortMode::Repository => left
                .repository
                .cmp(&right.repository)
                .then_with(|| right.priority.cmp(&left.priority))
                .then_with(|| left.title.cmp(&right.title)),
            crate::core::WorkSortMode::State => work_state_sort_rank(left, left_meta)
                .cmp(&work_state_sort_rank(right, right_meta))
                .then_with(|| right.priority.cmp(&left.priority))
                .then_with(|| left.repository.cmp(&right.repository))
                .then_with(|| left.title.cmp(&right.title)),
        }
    });
    filtered
}
