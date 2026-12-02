//! Cockpit tab parsing, project enrollment, and Cairn form/payload validation.

#[test]
fn parses_cockpit_tabs_and_validates_project_enrollment() {
    let tab = crate::core::CockpitTab::parse("cairn").unwrap_or_else(|_| unreachable!());
    assert_eq!(tab, crate::core::CockpitTab::Cairn);
    let editor_tab = crate::core::CockpitTab::parse("editor").unwrap_or_else(|_| unreachable!());
    assert_eq!(editor_tab, crate::core::CockpitTab::Editor);
    assert_eq!(
        crate::core::CockpitTab::Panes.next(),
        crate::core::CockpitTab::Cairn
    );
    assert_eq!(
        crate::core::CockpitTab::Cairn.next(),
        crate::core::CockpitTab::Editor
    );
    assert_eq!(
        crate::core::CockpitTab::Editor.next(),
        crate::core::CockpitTab::Egglog
    );
    assert!(crate::core::CockpitTab::parse("nonexistent").is_err());

    let auth = crate::core::suite::test_peer_admin_auth();
    let enroll_ok = crate::core::validate_project_enroll_form(
        &auth,
        &crate::core::ProjectEnrollForm {
            repository: "onixresearch/kiln".to_owned(),
            project: "kiln".to_owned(),
            checkout: "/home/brittonr/git/OnixResearch/kiln".to_owned(),
            dispatchable: true,
        },
        None,
    )
    .unwrap_or_else(|_| unreachable!());
    assert!(enroll_ok.summary().contains("ENROLL"));

    let enroll_payload = crate::core::build_enroll_project_payload(
        "onixresearch/kiln",
        "kiln",
        Some("/home/brittonr/git/OnixResearch/kiln"),
        "dispatchable",
    )
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        enroll_payload
            .get("mode")
            .and_then(serde_json::Value::as_str),
        Some("dispatchable")
    );
    assert_eq!(
        crate::core::build_remove_project_payload("onixresearch/kiln", true)
            .unwrap_or_else(|_| unreachable!())
            .get("cancel_queued_work")
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );
}

#[test]
fn validates_cairn_create_and_artifact_payloads() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let projects = vec![crate::core::suite::test_kiln_project()];
    let create_ok = crate::core::validate_cairn_create_form(
        &auth,
        &projects,
        &[],
        &crate::core::CairnCreateForm {
            repository: "onixresearch/kiln".to_owned(),
            change_id: "add-cairn-ui".to_owned(),
            request: "Build full Cairn management tab".to_owned(),
            domain: "cockpit".to_owned(),
        },
    )
    .unwrap_or_else(|_| unreachable!());
    assert!(create_ok.summary().contains("CREATE Cairn"));

    assert_eq!(
        crate::core::build_cairn_detail_subpath("onixresearch/kiln", "add-cairn-ui", false)
            .unwrap_or_else(|_| unreachable!()),
        "/cairn/detail?repository=onixresearch%2Fkiln&change=add-cairn-ui&archived=false"
    );
    assert_eq!(
        crate::core::build_cairn_artifact_payload(
            "onixresearch/kiln",
            "add-cairn-ui",
            "proposal",
            "# Proposal"
        )
        .unwrap_or_else(|_| unreachable!())
        .get("artifact")
        .and_then(serde_json::Value::as_str),
        Some("proposal")
    );
    assert_eq!(
        crate::core::build_cairn_validate_payload("onixresearch/kiln", "add-cairn-ui")
            .unwrap_or_else(|_| unreachable!())
            .get("change_id")
            .and_then(serde_json::Value::as_str),
        Some("add-cairn-ui")
    );
}

#[test]
fn builds_cairn_depend_promote_and_archive_payloads() {
    assert_eq!(
        crate::core::build_cairn_depend_payload(
            "onixresearch/kiln",
            "add-cairn-ui",
            "base-api",
            "add"
        )
        .unwrap_or_else(|_| unreachable!())
        .get("action")
        .and_then(serde_json::Value::as_str),
        Some("add")
    );
    assert_eq!(
        crate::core::build_cairn_promote_payload(&crate::core::CairnPromoteSpec {
            repository: "onixresearch/kiln",
            change_id: "add-cairn-ui",
            priority: 90,
            is_interactive: true,
            permitted_paths: &["src/main.rs".to_owned()],
            budget_attempts: 3,
        })
        .unwrap_or_else(|_| unreachable!())
        .get("priority")
        .and_then(serde_json::Value::as_u64),
        Some(90)
    );
    assert_eq!(
        crate::core::build_cairn_archive_payload(
            "onixresearch/kiln",
            "add-cairn-ui",
            Some("shipped")
        )
        .unwrap_or_else(|_| unreachable!())
        .get("reason")
        .and_then(serde_json::Value::as_str),
        Some("shipped")
    );
}

#[test]
fn rejects_invalid_project_and_cairn_create_inputs() {
    let auth = crate::core::suite::test_peer_admin_auth();
    let projects = vec![crate::core::suite::test_kiln_project()];

    assert!(
        crate::core::validate_project_enroll_form(
            &auth,
            &crate::core::ProjectEnrollForm {
                repository: "invalid-no-slash".to_owned(),
                project: "kiln".to_owned(),
                checkout: String::new(),
                dispatchable: false,
            },
            None,
        )
        .is_err()
    );
    assert!(
        crate::core::build_enroll_project_payload("a/b", "slug", Some("relative/path"), "observed")
            .is_err()
    );
    assert!(
        crate::core::build_enroll_project_payload("a/b", "slug", Some("/tmp/../etc"), "observed")
            .is_err()
    );
    assert!(crate::core::build_enroll_project_payload("a/b", "slug", None, "invalid").is_err());
    assert!(
        crate::core::validate_cairn_create_form(
            &auth,
            &projects,
            &[],
            &crate::core::CairnCreateForm {
                repository: "onixresearch/kiln".to_owned(),
                change_id: "Bad_CamelCase".to_owned(),
                request: "desc".to_owned(),
                domain: String::new(),
            },
        )
        .is_err()
    );
    assert!(
        crate::core::validate_cairn_create_form(
            &auth,
            &projects,
            &[],
            &crate::core::CairnCreateForm {
                repository: "onixresearch/kiln".to_owned(),
                change_id: "good-id".to_owned(),
                request: "   ".to_owned(),
                domain: String::new(),
            },
        )
        .is_err()
    );
}

#[test]
fn rejects_invalid_cairn_artifact_depend_and_promote_inputs() {
    assert!(crate::core::build_cairn_artifact_payload("a/b", "good-id", "spec", "# x").is_err());
    assert!(
        crate::core::build_cairn_artifact_payload("a/b", "good-id", "proposal", "   ").is_err()
    );
    assert!(crate::core::build_cairn_depend_payload("a/b", "same-id", "same-id", "add").is_err());
    assert!(
        crate::core::build_cairn_depend_payload("a/b", "same-id", "other-id", "replace").is_err()
    );
    assert!(
        crate::core::build_cairn_promote_payload(&crate::core::CairnPromoteSpec {
            repository: "a/b",
            change_id: "good-id",
            priority: 0,
            is_interactive: true,
            permitted_paths: &[],
            budget_attempts: 3,
        })
        .is_err()
    );
    assert!(
        crate::core::build_cairn_promote_payload(&crate::core::CairnPromoteSpec {
            repository: "a/b",
            change_id: "good-id",
            priority: 80,
            is_interactive: true,
            permitted_paths: &[],
            budget_attempts: 0,
        })
        .is_err()
    );
}
