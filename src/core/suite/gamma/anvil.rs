//! Extended work metadata parsing, sorting/filtering, and admit-form validation.

fn sample_work_json() -> serde_json::Value {
    serde_json::json!({
        "ready_unclaimed": 2,
        "total_ranked": 3,
        "total_blocked": 1,
        "ranked": [
            {
                "identity": "abcd1234abcd1234",
                "priority": 40,
                "repository": "onixresearch/kiln",
                "title": "low-fleet",
                "interactive": true,
                "exhausted": false,
                "attempt_count": 0,
                "budget_attempts": 3,
                "revision": 7,
                "requested_outcome": "Fix the widget layout",
                "permitted_paths": ["src/main.rs"],
                "sources": [{ "kind": "cairn_task", "native_id": "greet-by-name/task-1" }]
            },
            {
                "identity": "efgh5678efgh5678",
                "priority": 90,
                "repository": "onixresearch/aspen",
                "title": "high-exh",
                "interactive": true,
                "exhausted": true,
                "attempt_count": 2,
                "budget_attempts": 2,
                "sources": [{ "kind": "github_issue", "native_id": "onixresearch/aspen#12" }]
            },
            {
                "identity": "ijkl9012ijkl9012",
                "priority": 70,
                "repository": "onixresearch/kiln",
                "title": "mid-lattice",
                "interactive": false,
                "exhausted": false,
                "attempt_count": 0
            }
        ],
        "blocked": [
            {
                "identity": "mnop3456mnop3456",
                "repository": "onixresearch/lattice",
                "title": "blk-item",
                "reasons": ["waiting on upstream"]
            }
        ]
    })
}

#[test]
fn parses_extended_work_meta_and_repo_summary() {
    let work_json = sample_work_json();
    let work_rows = crate::core::parse_work_json(&work_json);
    let (meta_map, _) = crate::core::parse_work_meta_and_summary(&work_json);
    let low_meta = meta_map
        .get(&crate::core::work_meta_key(
            "onixresearch/kiln",
            "low-fleet",
        ))
        .unwrap_or_else(|| unreachable!());
    assert_eq!(low_meta.work_id, "abcd1234abcd1234");
    assert_eq!(low_meta.revision, Some(7));
    assert_eq!(
        low_meta.requested_outcome.as_deref(),
        Some("Fix the widget layout")
    );
    assert_eq!(
        low_meta.sources,
        vec!["cairn_task: greet-by-name/task-1".to_owned()]
    );

    let repo_summary = crate::core::summarize_work_repos(&work_rows);
    assert_eq!(
        repo_summary,
        vec![
            ("onixresearch/kiln".to_owned(), 2),
            ("onixresearch/aspen".to_owned(), 1),
            ("onixresearch/lattice".to_owned(), 1),
        ]
    );
}

#[test]
fn sorts_work_by_priority_state_and_repository() {
    let work_json = sample_work_json();
    let work_rows = crate::core::parse_work_json(&work_json);
    let (meta_map, _) = crate::core::parse_work_meta_and_summary(&work_json);

    let by_prio = crate::core::filter_and_sort_work(
        &work_rows,
        &meta_map,
        &crate::core::WorkFilterQuery {
            status_filter: crate::core::WorkStatusFilter::All,
            repo_filter: None,
            text_filter: "",
            sort_mode: crate::core::WorkSortMode::Priority,
            mine_for: None,
        },
    );
    assert_eq!(
        by_prio.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(),
        vec!["high-exh", "mid-lattice", "low-fleet", "blk-item"]
    );

    let by_state = crate::core::filter_and_sort_work(
        &work_rows,
        &meta_map,
        &crate::core::WorkFilterQuery {
            status_filter: crate::core::WorkStatusFilter::All,
            repo_filter: None,
            text_filter: "",
            sort_mode: crate::core::WorkSortMode::State,
            mine_for: None,
        },
    );
    assert_eq!(
        by_state
            .iter()
            .map(|w| w.title.as_str())
            .collect::<Vec<_>>(),
        vec!["low-fleet", "high-exh", "blk-item", "mid-lattice"]
    );

    let by_repo = crate::core::filter_and_sort_work(
        &work_rows,
        &meta_map,
        &crate::core::WorkFilterQuery {
            status_filter: crate::core::WorkStatusFilter::All,
            repo_filter: None,
            text_filter: "",
            sort_mode: crate::core::WorkSortMode::Repository,
            mine_for: None,
        },
    );
    assert_eq!(
        by_repo.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(),
        vec!["high-exh", "mid-lattice", "low-fleet", "blk-item"]
    );
}

#[test]
fn filters_work_by_status_and_repository_chip() {
    let work_json = sample_work_json();
    let work_rows = crate::core::parse_work_json(&work_json);
    let (meta_map, _) = crate::core::parse_work_meta_and_summary(&work_json);

    let exh_only = crate::core::filter_and_sort_work(
        &work_rows,
        &meta_map,
        &crate::core::WorkFilterQuery {
            status_filter: crate::core::WorkStatusFilter::Exhausted,
            repo_filter: None,
            text_filter: "",
            sort_mode: crate::core::WorkSortMode::Priority,
            mine_for: None,
        },
    );
    assert_eq!(exh_only.len(), 1);
    assert_eq!(exh_only.first().map(|w| w.title.as_str()), Some("high-exh"));

    let kiln_lat = crate::core::filter_and_sort_work(
        &work_rows,
        &meta_map,
        &crate::core::WorkFilterQuery {
            status_filter: crate::core::WorkStatusFilter::Lattice,
            repo_filter: Some("onixresearch/kiln"),
            text_filter: "",
            sort_mode: crate::core::WorkSortMode::Priority,
            mine_for: None,
        },
    );
    assert_eq!(kiln_lat.len(), 1);
    assert_eq!(
        kiln_lat.first().map(|w| w.title.as_str()),
        Some("mid-lattice")
    );
}

#[test]
fn validates_work_admit_form_positive_and_negative() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let projects = vec![crate::core::suite::test_kiln_project()];
    let valid_form = crate::core::WorkAdmitForm {
        repository: "onixresearch/kiln".to_owned(),
        title: "new-task".to_owned(),
        requested_outcome: "Implement feature X".to_owned(),
        permitted_paths: "crates/kiln-fleet/src, src/main.rs".to_owned(),
        priority: "85".to_owned(),
        interactive: true,
        budget_attempts: "3".to_owned(),
    };
    let admitted = crate::core::validate_work_admit_form(&auth, &projects, &valid_form)
        .unwrap_or_else(|_| unreachable!());
    let crate::core::PendingMutation::AdmitWork {
        witness,
        permitted_paths,
        interactive: is_interactive,
        ..
    } = admitted
    else {
        unreachable!()
    };
    assert!(is_interactive);
    assert_eq!(witness.as_inner().repository.as_str(), "onixresearch/kiln");
    assert_eq!(witness.as_inner().title, "new-task");
    assert_eq!(witness.as_inner().priority.get(), 85);
    assert_eq!(witness.as_inner().budget_attempts.get(), 3);
    assert_eq!(
        permitted_paths,
        vec!["crates/kiln-fleet/src".to_owned(), "src/main.rs".to_owned()]
    );

    let bad_repo = crate::core::WorkAdmitForm {
        repository: "noslash".to_owned(),
        ..valid_form.clone()
    };
    assert!(crate::core::validate_work_admit_form(&auth, &projects, &bad_repo).is_err());

    let bad_prio = crate::core::WorkAdmitForm {
        priority: "256".to_owned(),
        ..valid_form.clone()
    };
    assert!(crate::core::validate_work_admit_form(&auth, &projects, &bad_prio).is_err());

    let bad_budget = crate::core::WorkAdmitForm {
        budget_attempts: "0".to_owned(),
        ..valid_form
    };
    assert!(crate::core::validate_work_admit_form(&auth, &projects, &bad_budget).is_err());
}
