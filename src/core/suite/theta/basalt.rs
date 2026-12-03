//! Unit tests for Slurm Cairn DAG launchable counts and candidate root selection.

fn make_cairn_change(
    repo: &str,
    id: &str,
    is_archived: bool,
    tasks: (u32, u32),
    deps: &[&str],
) -> crate::core::CairnChangeSummaryView {
    let (done, total) = tasks;
    crate::core::CairnChangeSummaryView {
        repository: repo.to_owned(),
        change_id: id.to_owned(),
        stage: "ready".to_owned(),
        archived: is_archived,
        has_proposal: true,
        has_design: true,
        has_tasks: total > 0,
        task_done: done,
        task_total: total,
        depends_on: deps.iter().map(|s| (*s).to_owned()).collect(),
        summary: String::new(),
        updated_ms: 0,
    }
}

fn sample_dag_launchability_changes() -> Vec<crate::core::CairnChangeSummaryView> {
    vec![
        make_cairn_change(
            "onixcomputer/onix-core",
            "done-standalone",
            false,
            (60, 60),
            &[],
        ),
        make_cairn_change("onixcomputer/onix-core", "todo-base", false, (2, 5), &[]),
        make_cairn_change(
            "onixcomputer/onix-core",
            "done-with-todo-dep",
            false,
            (4, 4),
            &["todo-base"],
        ),
        make_cairn_change("onixcomputer/onix-core", "empty-tasks", false, (0, 0), &[]),
        make_cairn_change("onixcomputer/onix-core", "archived-todo", true, (0, 3), &[]),
        make_cairn_change("onixresearch/all-done", "only-done", false, (3, 3), &[]),
    ]
}

#[test]
fn slurm_cairn_dag_launchable_count_excludes_completed_standalone_changes() {
    let changes = sample_dag_launchability_changes();

    assert!(
        changes
            .first()
            .is_some_and(crate::core::cairn_change_tasks_complete)
    );
    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(
            &changes,
            "onixcomputer/onix-core",
            Some("done-standalone"),
        ),
        0
    );
    // Root tasks already 100% completed are never launchable even when an ancestor
    // has unchecked tasks (`CairnDagLaunchability::RootAlreadyCompleted`).
    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(
            &changes,
            "onixcomputer/onix-core",
            Some("done-with-todo-dep"),
        ),
        0
    );
    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(
            &changes,
            "onixcomputer/onix-core",
            Some("todo-base"),
        ),
        1
    );
    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(
            &changes,
            "onixcomputer/onix-core",
            Some("empty-tasks"),
        ),
        1
    );
    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(
            &changes,
            "onixcomputer/onix-core",
            Some("archived-todo"),
        ),
        0
    );
    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(
            &changes,
            "onixcomputer/onix-core",
            Some("missing"),
        ),
        0
    );
}

#[test]
fn slurm_cairn_dag_launchable_count_for_repos_and_candidates() {
    let changes = sample_dag_launchability_changes();

    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(&changes, "onixcomputer/onix-core", None),
        2
    );
    assert_eq!(
        crate::core::slurm_cairn_dag_launchable_count(&changes, "onixresearch/all-done", None),
        0
    );
    assert_eq!(
        crate::core::slurm_cairn_dag_candidate_changes(&changes, "onixcomputer/onix-core"),
        vec!["empty-tasks".to_owned(), "todo-base".to_owned()]
    );
    assert!(
        crate::core::slurm_cairn_dag_candidate_changes(&changes, "onixresearch/all-done")
            .is_empty()
    );
}
