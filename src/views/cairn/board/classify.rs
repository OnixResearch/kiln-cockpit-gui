//! Pure Cairn summary text sanitizer and effective lifecycle stage bucketing.

/// Effective lifecycle bucket for a Cairn change in the Cockpit board.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum EffectiveCairnStage {
    Proposal,
    Design,
    Tasks,
    Ready,
    Completed,
    Archived,
}

impl EffectiveCairnStage {
    #[must_use]
    pub(super) const fn badge_label(self) -> &'static str {
        match self {
            Self::Proposal => "PROPOSAL",
            Self::Design => "DESIGN",
            Self::Tasks => "TASKS",
            Self::Ready => "READY",
            Self::Completed => "COMPLETED",
            Self::Archived => "ARCHIVED",
        }
    }

    #[must_use]
    pub(super) const fn tone(self) -> crate::theme::SignalTone {
        match self {
            Self::Ready | Self::Completed => crate::theme::SignalTone::Success,
            Self::Tasks => crate::theme::SignalTone::Info,
            Self::Design => crate::theme::SignalTone::Warning,
            Self::Proposal | Self::Archived => crate::theme::SignalTone::Queued,
        }
    }
}

/// Classify a Cairn change into its effective UI phase bucket.
///
/// Changes with incomplete tasks (`task_total > 0 && task_done < task_total`) are
/// classified under [`EffectiveCairnStage::Tasks`] rather than `Ready`, even when the
/// backend reports `stage = "ready"` (all spec files present).
#[must_use]
pub(super) fn effective_cairn_stage(
    change: &crate::core::CairnChangeSummaryView,
) -> EffectiveCairnStage {
    if change.archived || change.stage.eq_ignore_ascii_case("archived") {
        return EffectiveCairnStage::Archived;
    }
    if crate::core::cairn_change_tasks_complete(change) {
        return EffectiveCairnStage::Completed;
    }
    if change.task_total > 0 && change.task_done < change.task_total {
        return EffectiveCairnStage::Tasks;
    }
    if !change.has_proposal {
        return EffectiveCairnStage::Proposal;
    }
    if !change.has_design {
        return EffectiveCairnStage::Design;
    }
    match change.stage.trim().to_ascii_lowercase().as_str() {
        "ready" => EffectiveCairnStage::Ready,
        "tasks" => EffectiveCairnStage::Tasks,
        "design" => EffectiveCairnStage::Design,
        _ => EffectiveCairnStage::Proposal,
    }
}

/// Summarize Cairn changes using [`effective_cairn_stage`] while preserving `total_active`
/// across all non-archived, non-completed changes.
#[must_use]
pub(super) fn summarize_effective_cairn_stages(
    changes: &[crate::core::CairnChangeSummaryView],
) -> crate::core::CairnStageCounts {
    let mut counts = crate::core::CairnStageCounts {
        total: changes.len(),
        ..crate::core::CairnStageCounts::default()
    };
    for c in changes {
        match effective_cairn_stage(c) {
            EffectiveCairnStage::Archived => {
                counts.archived = counts.archived.saturating_add(1);
            }
            EffectiveCairnStage::Completed => {
                counts.completed = counts.completed.saturating_add(1);
            }
            EffectiveCairnStage::Proposal => {
                counts.total_active = counts.total_active.saturating_add(1);
                counts.proposal = counts.proposal.saturating_add(1);
            }
            EffectiveCairnStage::Design => {
                counts.total_active = counts.total_active.saturating_add(1);
                counts.design = counts.design.saturating_add(1);
            }
            EffectiveCairnStage::Tasks => {
                counts.total_active = counts.total_active.saturating_add(1);
                counts.tasks = counts.tasks.saturating_add(1);
            }
            EffectiveCairnStage::Ready => {
                counts.total_active = counts.total_active.saturating_add(1);
                counts.ready = counts.ready.saturating_add(1);
            }
        }
    }
    counts
}

/// Filter and deterministically sort Cairn changes using [`effective_cairn_stage`].
#[must_use]
pub(super) fn filter_effective_cairn_changes<'a>(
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
            let eff = effective_cairn_stage(c);
            let is_stage_ok = match stage {
                crate::core::CairnStageFilter::All => !matches!(
                    eff,
                    EffectiveCairnStage::Archived | EffectiveCairnStage::Completed
                ),
                crate::core::CairnStageFilter::Completed => {
                    eff == EffectiveCairnStage::Completed
                }
                crate::core::CairnStageFilter::Archived => eff == EffectiveCairnStage::Archived,
                crate::core::CairnStageFilter::Proposal => eff == EffectiveCairnStage::Proposal,
                crate::core::CairnStageFilter::Design => eff == EffectiveCairnStage::Design,
                crate::core::CairnStageFilter::Tasks => eff == EffectiveCairnStage::Tasks,
                crate::core::CairnStageFilter::Ready => eff == EffectiveCairnStage::Ready,
            };
            if !is_stage_ok {
                return false;
            }
            crate::core::matches_filter(text_filter, &c.repository)
                || crate::core::matches_filter(text_filter, &c.change_id)
                || crate::core::matches_filter(text_filter, &c.stage)
                || crate::core::matches_filter(text_filter, eff.badge_label())
                || crate::core::matches_filter(text_filter, &c.summary)
                || c.depends_on
                    .iter()
                    .any(|d| crate::core::matches_filter(text_filter, d))
        })
        .collect();
    out.sort_by(|a, b| {
        let is_a_archived = effective_cairn_stage(a) == EffectiveCairnStage::Archived;
        let is_b_archived = effective_cairn_stage(b) == EffectiveCairnStage::Archived;
        is_a_archived
            .cmp(&is_b_archived)
            .then_with(|| b.updated_ms.cmp(&a.updated_ms))
            .then_with(|| a.repository.cmp(&b.repository))
            .then_with(|| a.change_id.cmp(&b.change_id))
    });
    out
}

/// Strip raw Markdown backticks, bold/italic markers, and LaTeX `$...$` / `$$...$$` math
/// delimiters from a Cairn summary preview while preserving normal prose and currency.
#[must_use]
pub(super) fn sanitize_cairn_summary(raw: &str) -> String {
    let without_math = strip_math_delimiters(raw);
    let mut cleaned = String::with_capacity(without_math.len());
    let chars: Vec<char> = without_math.chars().collect();
    let mut i = 0usize;
    let mut last_was_space = true;

    while let Some(&ch) = chars.get(i) {
        if ch == '`' {
            i += 1;
            continue;
        }
        if (ch == '*' || ch == '_') && chars.get(i + 1) == Some(&ch) {
            i += 2;
            continue;
        }
        if ch.is_whitespace() {
            if !last_was_space {
                cleaned.push(' ');
                last_was_space = true;
            }
            i += 1;
            continue;
        }
        cleaned.push(ch);
        last_was_space = false;
        i += 1;
    }

    cleaned.trim().to_owned()
}

fn strip_math_delimiters(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;

    while let Some(&ch) = chars.get(i) {
        if ch != '$' {
            out.push(ch);
            i += 1;
            continue;
        }
        let is_double = chars.get(i + 1) == Some(&'$');
        let delim_len = if is_double { 2 } else { 1 };
        let content_start = i + delim_len;
        if let Some(close_idx) = find_closing_dollar(&chars, content_start, is_double) {
            let inner: String = chars
                .get(content_start..close_idx)
                .map(|slice| slice.iter().collect())
                .unwrap_or_default();
            let trimmed_inner = inner.trim();
            // Preserve currency like "$50 to $100" when single-$ starts with a digit and contains space.
            let looks_like_currency = !is_double
                && trimmed_inner.starts_with(|c: char| c.is_ascii_digit())
                && trimmed_inner.contains(' ');
            if !trimmed_inner.is_empty() && !looks_like_currency {
                out.push_str(&clean_latex_commands(trimmed_inner));
                i = close_idx + delim_len;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn find_closing_dollar(chars: &[char], start: usize, is_double: bool) -> Option<usize> {
    let mut j = start;
    while let Some(&ch) = chars.get(j) {
        if ch == '\n' {
            return None;
        }
        if ch == '$' {
            if is_double {
                if chars.get(j + 1) == Some(&'$') {
                    return Some(j);
                }
            } else {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}

fn clean_latex_commands(math: &str) -> String {
    math.replace("\\log", "log")
        .replace("\\times", "×")
        .replace("\\le", "<=")
        .replace("\\ge", ">=")
        .replace("\\cdot", "·")
        .replace("\\to", "->")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_change(
        id: &str,
        stage: &str,
        has_proposal: bool,
        has_design: bool,
        has_tasks: bool,
        task_done: u32,
        task_total: u32,
    ) -> crate::core::CairnChangeSummaryView {
        crate::core::CairnChangeSummaryView {
            repository: "onixresearch/kiln".to_owned(),
            change_id: id.to_owned(),
            stage: stage.to_owned(),
            has_proposal,
            has_design,
            has_tasks,
            task_done,
            task_total,
            ..crate::core::CairnChangeSummaryView::default()
        }
    }

    #[test]
    fn sanitize_cairn_summary_strips_backticks_and_latex_math() {
        assert_eq!(
            sanitize_cairn_summary("Optimize `onixresearch/kiln` scheduler to $O(N)$ time"),
            "Optimize onixresearch/kiln scheduler to O(N) time"
        );
        assert_eq!(
            sanitize_cairn_summary("Reduce **latency** from $O(N^2)$ to $O(N \\log N)$ in `core`"),
            "Reduce latency from O(N^2) to O(N log N) in core"
        );
        assert_eq!(
            sanitize_cairn_summary("Budget cap $50 to $100 per run"),
            "Budget cap $50 to $100 per run"
        );
        assert_eq!(
            sanitize_cairn_summary("Display math $$A \\times B$$ and ```code```"),
            "Display math A × B and code"
        );
    }

    #[test]
    fn effective_stage_buckets_incomplete_tasks_into_tasks_and_keeps_all_active() {
        let changes = vec![
            sample_change("c-tasks-zero", "ready", true, true, true, 0, 3),
            sample_change("c-tasks-partial", "ready", true, true, true, 5, 7),
            sample_change("c-ready-clean", "ready", true, true, false, 0, 0),
            sample_change("c-design", "ready", true, false, false, 0, 0),
            sample_change("c-proposal", "proposal", false, false, false, 0, 0),
            sample_change("c-done", "ready", true, true, true, 4, 4),
        ];

        let counts = summarize_effective_cairn_stages(&changes);
        assert_eq!(counts.total_active, 5);
        assert_eq!(counts.tasks, 2);
        assert_eq!(counts.ready, 1);
        assert_eq!(counts.design, 1);
        assert_eq!(counts.proposal, 1);
        assert_eq!(counts.completed, 1);

        let all_active = filter_effective_cairn_changes(
            &changes,
            crate::core::CairnStageFilter::All,
            None,
            "",
        );
        assert_eq!(all_active.len(), 5);

        let tasks_only = filter_effective_cairn_changes(
            &changes,
            crate::core::CairnStageFilter::Tasks,
            None,
            "",
        );
        assert_eq!(tasks_only.len(), 2);

        let ready_only = filter_effective_cairn_changes(
            &changes,
            crate::core::CairnStageFilter::Ready,
            None,
            "",
        );
        assert_eq!(ready_only.len(), 1);
        assert_eq!(
            ready_only.first().map(|c| c.change_id.as_str()),
            Some("c-ready-clean")
        );
    }
}
