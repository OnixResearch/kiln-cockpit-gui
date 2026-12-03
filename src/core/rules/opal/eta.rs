//! Slurm Cairn DAG candidate selectors and launchability evaluation.

/// Deduplicated, sorted list of candidate repositories for the Slurm Cairn DAG launcher
/// (union of enrolled projects and loaded Cairn changes).
#[must_use]
pub fn slurm_cairn_dag_candidate_repos(
    projects: &[crate::core::ProjectRecordView],
    changes: &[crate::core::CairnChangeSummaryView],
) -> Vec<String> {
    let mut repos: Vec<String> = projects
        .iter()
        .map(|p| p.repository.clone())
        .chain(changes.iter().map(|c| c.repository.clone()))
        .filter(|r| !r.trim().is_empty())
        .collect();
    repos.sort();
    repos.dedup();
    repos
}

/// True when an active Cairn change has a non-empty task checklist with every
/// task already marked complete (`task_total > 0 && task_done >= task_total`).
#[must_use]
pub fn cairn_change_tasks_complete(change: &crate::core::CairnChangeSummaryView) -> bool {
    kiln_fleet_core::cairn_dag::cairn_change_tasks_complete(change.task_done, change.task_total)
}

/// Evaluate live Slurm Cairn DAG launchability by delegating directly to the
/// single-source-of-truth `kiln_fleet_core::cairn_dag::evaluate_cairn_dag_launchability`.
#[must_use]
pub fn evaluate_cairn_dag_launchability(
    changes: &[crate::core::CairnChangeSummaryView],
    repository: &str,
    root_change_id: Option<&str>,
) -> crate::core::CairnDagLaunchability {
    let candidates = crate::core::cairn_launch_candidates(changes);
    kiln_fleet_core::cairn_dag::evaluate_cairn_dag_launchability(
        &candidates,
        repository,
        root_change_id,
    )
}

/// Count how many active Cairn nodes in `repository` (optionally rooted at
/// `root_change_id`) would be submitted by a live Slurm Cairn DAG launch (`0`
/// if blocked by completion, archive, missing root, or dependency cycle).
#[must_use]
pub(crate) fn slurm_cairn_dag_launchable_count(
    changes: &[crate::core::CairnChangeSummaryView],
    repository: &str,
    root_change_id: Option<&str>,
) -> usize {
    usize::try_from(
        evaluate_cairn_dag_launchability(changes, repository, root_change_id).launchable_nodes(),
    )
    .unwrap_or(usize::MAX)
}

/// Sorted non-archived, launchable Cairn change IDs belonging to `repository`
/// for optional DAG root selection. Excludes standalone changes whose tasks
/// are already 100% complete so the launcher never offers a doomed root.
#[must_use]
pub fn slurm_cairn_dag_candidate_changes(
    changes: &[crate::core::CairnChangeSummaryView],
    repository: &str,
) -> Vec<String> {
    let repo = repository.trim();
    let mut ids: Vec<String> = changes
        .iter()
        .filter(|c| {
            !c.archived
                && c.repository.eq_ignore_ascii_case(repo)
                && slurm_cairn_dag_launchable_count(changes, repo, Some(&c.change_id)) > 0
        })
        .map(|c| c.change_id.clone())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}
