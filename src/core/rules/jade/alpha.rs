//! Cairn stage classification, repository summaries, filtering, and merge helpers.

const MAX_CAIRN_REPO_ENTRIES: usize = 4_096;
const MAX_MERGED_CAIRN_CHANGES: usize = 8_192;

/// Classify a Cairn change's lifecycle stage into a semantic [`crate::core::SignalTone`].
#[must_use]
pub fn classify_cairn_stage_tone(stage: &str, archived: bool) -> crate::core::SignalTone {
    if archived || stage.eq_ignore_ascii_case("archived") {
        return crate::core::SignalTone::Queued;
    }
    match stage.to_ascii_lowercase().as_str() {
        "ready" => crate::core::SignalTone::Success,
        "tasks" => crate::core::SignalTone::Info,
        "design" => crate::core::SignalTone::Warning,
        _ => crate::core::SignalTone::Queued,
    }
}

/// Summarize Cairn changes by lifecycle stage (`proposal`, `design`, `tasks`, `ready`, `archived`).
#[must_use]
pub fn summarize_cairn_stages(
    changes: &[crate::core::CairnChangeSummaryView],
) -> crate::core::CairnStageCounts {
    let mut counts = crate::core::CairnStageCounts {
        total: changes.len(),
        ..crate::core::CairnStageCounts::default()
    };
    for c in changes {
        if c.archived || c.stage.eq_ignore_ascii_case("archived") {
            counts.archived = counts.archived.saturating_add(1);
            continue;
        }
        if crate::core::cairn_change_tasks_complete(c) {
            counts.completed = counts.completed.saturating_add(1);
            continue;
        }
        counts.total_active = counts.total_active.saturating_add(1);
        match c.stage.to_ascii_lowercase().as_str() {
            "ready" => counts.ready = counts.ready.saturating_add(1),
            "tasks" => counts.tasks = counts.tasks.saturating_add(1),
            "design" => counts.design = counts.design.saturating_add(1),
            _ => counts.proposal = counts.proposal.saturating_add(1),
        }
    }
    counts
}

/// Summarize unique repositories across Cairn changes, ordered by count descending
/// then repository name ascending.
#[must_use]
pub(crate) fn summarize_cairn_repos(
    changes: &[crate::core::CairnChangeSummaryView],
) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for c in changes {
        if counts.len() >= MAX_CAIRN_REPO_ENTRIES {
            break;
        }
        let repo = c.repository.trim();
        if repo.is_empty() {
            continue;
        }
        *counts.entry(repo.to_owned()).or_insert(0) += 1;
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// Returns `true` when `filter` matches a project's repository, slug, checkout path, mode, or source.
#[must_use]
pub fn project_matches_filter(project: &crate::core::ProjectRecordView, filter: &str) -> bool {
    crate::core::matches_filter(filter, &project.repository)
        || crate::core::matches_filter(filter, &project.project)
        || crate::core::matches_filter(filter, &project.mode)
        || crate::core::matches_filter(filter, &project.source)
        || project
            .checkout
            .as_deref()
            .is_some_and(|path| crate::core::matches_filter(filter, path))
}

/// Filter and deterministically sort Cairn changes by stage pill, repository chip, and text filter.
#[must_use]
pub fn filter_cairn_changes<'a>(
    changes: &'a [crate::core::CairnChangeSummaryView],
    stage: crate::core::CairnStageFilter,
    repo_filter: Option<&str>,
    text_filter: &str,
) -> Vec<&'a crate::core::CairnChangeSummaryView> {
    let repo_chip = repo_filter.map(str::trim).filter(|r| !r.is_empty());
    let mut out: Vec<&'a crate::core::CairnChangeSummaryView> = changes
        .iter()
        .filter(|c| {
            if let Some(repo) = repo_chip
                && c.repository != repo
            {
                return false;
            }
            let is_archived = c.archived || c.stage.eq_ignore_ascii_case("archived");
            let is_completed = !is_archived && crate::core::cairn_change_tasks_complete(c);
            let is_stage_ok = match stage {
                crate::core::CairnStageFilter::All => !is_archived && !is_completed,
                crate::core::CairnStageFilter::Completed => is_completed,
                crate::core::CairnStageFilter::Archived => is_archived,
                crate::core::CairnStageFilter::Proposal => {
                    !is_archived && !is_completed && c.stage.eq_ignore_ascii_case("proposal")
                }
                crate::core::CairnStageFilter::Design => {
                    !is_archived && !is_completed && c.stage.eq_ignore_ascii_case("design")
                }
                crate::core::CairnStageFilter::Tasks => {
                    !is_archived && !is_completed && c.stage.eq_ignore_ascii_case("tasks")
                }
                crate::core::CairnStageFilter::Ready => {
                    !is_archived && !is_completed && c.stage.eq_ignore_ascii_case("ready")
                }
            };
            if !is_stage_ok {
                return false;
            }
            crate::core::matches_filter(text_filter, &c.repository)
                || crate::core::matches_filter(text_filter, &c.change_id)
                || crate::core::matches_filter(text_filter, &c.stage)
                || crate::core::matches_filter(text_filter, &c.summary)
                || c.depends_on
                    .iter()
                    .any(|d| crate::core::matches_filter(text_filter, d))
        })
        .collect();
    out.sort_by(|a, b| {
        let is_a_archived = a.archived || a.stage.eq_ignore_ascii_case("archived");
        let is_b_archived = b.archived || b.stage.eq_ignore_ascii_case("archived");
        is_a_archived
            .cmp(&is_b_archived)
            .then_with(|| b.updated_ms.cmp(&a.updated_ms))
            .then_with(|| a.repository.cmp(&b.repository))
            .then_with(|| a.change_id.cmp(&b.change_id))
    });
    out
}

/// Merge active Cairn changes with lazily cached archived Cairn changes,
/// deduplicating by `(repository, change_id)` so active entries take precedence.
#[must_use]
pub fn merge_active_and_archived_cairn_changes(
    active: Vec<crate::core::CairnChangeSummaryView>,
    archived: &[crate::core::CairnChangeSummaryView],
) -> Vec<crate::core::CairnChangeSummaryView> {
    let mut seen: std::collections::BTreeSet<(String, String)> = active
        .iter()
        .map(|c| (c.repository.clone(), c.change_id.clone()))
        .collect();
    let mut merged = active;
    merged.reserve(archived.len().min(MAX_MERGED_CAIRN_CHANGES));
    for chg in archived {
        if merged.len() >= MAX_MERGED_CAIRN_CHANGES {
            break;
        }
        let key = (chg.repository.clone(), chg.change_id.clone());
        if seen.insert(key) {
            merged.push(chg.clone());
        }
    }
    merged
}
