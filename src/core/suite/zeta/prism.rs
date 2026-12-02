//! Bounded wire newtype rejection tests for priorities, budgets, slugs, handles, and hex IDs.

fn admit_spec<'a>(
    repository: &'a str,
    priority: u64,
    budget_attempts: u32,
) -> crate::core::AdmitWorkSpec<'a> {
    crate::core::AdmitWorkSpec {
        repository,
        title: "t",
        requested_outcome: "o",
        priority,
        permitted_paths: &[],
        is_interactive: true,
        budget_attempts,
    }
}

#[test]
fn rejects_out_of_range_work_priority() {
    let work_id = "0123456789abcdef".repeat(4);

    assert!(crate::core::build_admit_work_request(&admit_spec("a/b", 0, 2)).is_err());
    assert!(crate::core::build_admit_work_request(&admit_spec("a/b", 256, 2)).is_err());
    assert!(crate::core::build_reprioritize_work_typed(&work_id, 0).is_err());
    assert!(crate::core::build_reprioritize_work_typed(&work_id, 256).is_err());
    assert!(
        crate::core::build_cairn_promote_request(&crate::core::CairnPromoteSpec {
            repository: "a/b",
            change_id: "ok-id",
            priority: 0,
            is_interactive: true,
            permitted_paths: &[],
            budget_attempts: 2,
        })
        .is_err()
    );
    let auth = crate::core::suite::test_peer_admin_auth();
    let projects = vec![crate::core::suite::test_kiln_project()];
    assert!(
        crate::core::validate_cairn_promote_inputs(
            &auth,
            &projects,
            &crate::core::CairnPromoteValidationSpec {
                repository: "onixresearch/kiln",
                change_id: "ok-id",
                is_archived: false,
                has_validation_passed: true,
                task_done: 0,
                task_total: 2,
                priority_raw: "256",
                is_interactive: true,
                permitted_paths_raw: "",
                budget_attempts_raw: "2",
            },
        )
        .is_err()
    );
}

#[test]
fn rejects_out_of_range_attempt_budget() {
    let work_id = "0123456789abcdef".repeat(4);

    assert!(crate::core::build_admit_work_request(&admit_spec("a/b", 50, 0)).is_err());
    assert!(crate::core::build_admit_work_request(&admit_spec("a/b", 50, 11)).is_err());
    assert!(crate::core::build_reset_work_budget_typed(&work_id, 0).is_err());
    assert!(crate::core::build_reset_work_budget_typed(&work_id, 11).is_err());
    assert!(
        crate::core::build_cairn_promote_request(&crate::core::CairnPromoteSpec {
            repository: "a/b",
            change_id: "ok-id",
            priority: 50,
            is_interactive: true,
            permitted_paths: &[],
            budget_attempts: 0,
        })
        .is_err()
    );
    assert!(
        crate::core::build_cairn_promote_request(&crate::core::CairnPromoteSpec {
            repository: "a/b",
            change_id: "ok-id",
            priority: 50,
            is_interactive: true,
            permitted_paths: &[],
            budget_attempts: 11,
        })
        .is_err()
    );
}

#[test]
fn rejects_malformed_repo_slugs_and_cairn_change_ids() {
    let oversized_repo = format!(
        "owner/{}",
        "a".repeat(kiln_fleet_core::wire_types::RepoSlug::MAX_BYTES)
    );
    for bad_repo in [
        "",
        "no-slash",
        "a/b/c",
        "../escape",
        "owner/..repo",
        ".hidden/repo",
        "owner/.hidden",
        "owner/repo.",
        "owner/re po",
        "owner\\repo",
        "owner/\0repo",
        oversized_repo.as_str(),
    ] {
        assert!(
            crate::core::build_admit_work_request(&admit_spec(bad_repo, 50, 2)).is_err(),
            "expected RepoSlug reject for {bad_repo:?}"
        );
        assert!(
            crate::core::build_remove_project_request(bad_repo, false).is_err(),
            "expected RepoSlug reject for {bad_repo:?}"
        );
        assert!(
            crate::core::build_cairn_validate_request(bad_repo, "ok-id").is_err(),
            "expected RepoSlug reject for {bad_repo:?}"
        );
    }

    let max_valid_cid = "a".repeat(kiln_fleet_core::wire_types::CairnChangeId::MAX_BYTES);
    assert!(crate::core::build_cairn_validate_request("a/b", &max_valid_cid).is_ok());
    let oversized_cid = "a".repeat(kiln_fleet_core::wire_types::CairnChangeId::MAX_BYTES + 1);
    for bad_cid in [
        "",
        "-leading",
        "UpperCase",
        "a/b",
        "a\\b",
        "..",
        "a..b",
        "a_b",
        "a b",
        "a\nb",
        oversized_cid.as_str(),
    ] {
        assert!(
            crate::core::build_cairn_validate_request("a/b", bad_cid).is_err(),
            "expected CairnChangeId reject for {bad_cid:?}"
        );
    }
}

#[test]
fn rejects_malformed_pane_handles_machines_and_hex_ids() {
    for bad_pane in [
        "", "-flag", "--help", "pane-1", "w1/p1", "w1\\p1", "w1..p1", "w1:p", ":p1", "w1:p1:p2",
        "t2 p",
    ] {
        assert!(
            crate::core::build_window_send_typed("aspen3", bad_pane, "hi").is_err(),
            "expected PaneHandle reject for {bad_pane:?}"
        );
        assert!(
            crate::core::build_pane_capture_ansi_subpath("aspen3", bad_pane, 100).is_err(),
            "expected PaneHandle reject for {bad_pane:?}"
        );
    }
    for bad_machine in ["", "-bad", "Aspen3", "bad_host", "a/b", "a.b"] {
        assert!(
            crate::core::build_window_send_typed(bad_machine, "t2p", "hi").is_err(),
            "expected MachineLabel reject for {bad_machine:?}"
        );
    }

    let upper_hex = "0123456789ABCDEF".repeat(4);
    let short_hex = "a".repeat(kiln_fleet_core::wire_types::HexIdentity::LEN - 1);
    for bad_id in [
        "",
        "work-123",
        "../bad",
        upper_hex.as_str(),
        short_hex.as_str(),
    ] {
        assert!(
            crate::core::build_reprioritize_work_typed(bad_id, 50).is_err(),
            "expected HexIdentity reject for {bad_id:?}"
        );
    }
}
