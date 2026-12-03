//! Project registry and Cairn change/detail/validation JSON parsing tests.

fn sample_cairn_changes_json() -> serde_json::Value {
    serde_json::json!({
        "changes": [
            {
                "repository": "onixresearch/kiln",
                "change_id": "add-cairn-ui",
                "stage": "ready",
                "archived": false,
                "has_proposal": true,
                "has_design": true,
                "has_tasks": true,
                "task_done": 2,
                "task_total": 4,
                "depends_on": ["base-api"],
                "summary": "Full Cairn UI",
                "updated_ms": 200
            },
            {
                "repository": "onixresearch/kiln",
                "change_id": "done-change",
                "stage": "ready",
                "archived": false,
                "has_proposal": true,
                "has_design": true,
                "has_tasks": true,
                "task_done": 3,
                "task_total": 3,
                "depends_on": [],
                "summary": "All tasks complete awaiting archive",
                "updated_ms": 175
            },
            {
                "repository": "onixresearch/kiln",
                "change_id": "draft-design",
                "stage": "design",
                "archived": false,
                "has_proposal": true,
                "has_design": true,
                "has_tasks": false,
                "task_done": 0,
                "task_total": 0,
                "depends_on": [],
                "summary": "Design phase",
                "updated_ms": 150
            },
            {
                "repository": "onixresearch/noble-lang",
                "change_id": "old-change",
                "stage": "archived",
                "archived": true,
                "updated_ms": 100
            },
            {
                "repository": "onixresearch/kiln"
            }
        ]
    })
}

#[test]
fn parses_projects_json_positive_and_negative() {
    let proj_val = serde_json::json!({
        "projects": [
            {
                "repository": "onixresearch/kiln",
                "project": "kiln",
                "checkout": "/home/brittonr/git/OnixResearch/kiln",
                "mode": "dispatchable",
                "source": "static",
                "enabled": true,
                "cairn_detected": true,
                "added_at_ms": 1700
            },
            {
                "repository": "onixresearch/noble-lang",
                "checkout": null
            },
            {
                "repository": "",
                "project": "bad"
            },
            "malformed-entry"
        ]
    });
    let projects = crate::core::parse_projects_json(&proj_val);
    assert_eq!(projects.len(), 2);
    let first = projects.first().unwrap_or_else(|| unreachable!());
    assert_eq!(first.repository, "onixresearch/kiln");
    assert_eq!(first.mode, "dispatchable");
    assert!(first.cairn_detected);
    let second = projects.get(1).unwrap_or_else(|| unreachable!());
    assert_eq!(second.project, "noble-lang");
    assert_eq!(second.mode, "observed");
    assert_eq!(second.source, "dynamic");

    assert!(crate::core::parse_projects_json(&serde_json::json!({})).is_empty());
    assert!(crate::core::parse_projects_json(&serde_json::Value::Null).is_empty());
}

#[test]
fn parses_and_filters_cairn_changes_and_tones() {
    let changes_val = sample_cairn_changes_json();
    let changes = crate::core::parse_cairn_changes_json(&changes_val);
    assert_eq!(changes.len(), 4);
    let counts = crate::core::summarize_cairn_stages(&changes);
    assert_eq!(counts.total, 4);
    assert_eq!(counts.total_active, 2);
    assert_eq!(counts.ready, 1);
    assert_eq!(counts.design, 1);
    assert_eq!(counts.completed, 1);
    assert_eq!(counts.archived, 1);

    assert_eq!(
        crate::core::classify_cairn_stage_tone("ready", false),
        crate::core::SignalTone::Success
    );
    assert_eq!(
        crate::core::classify_cairn_stage_tone("tasks", false),
        crate::core::SignalTone::Info
    );
    assert_eq!(
        crate::core::classify_cairn_stage_tone("design", false),
        crate::core::SignalTone::Warning
    );
    assert_eq!(
        crate::core::classify_cairn_stage_tone("ready", true),
        crate::core::SignalTone::Queued
    );

    let ready_only = crate::core::filter_cairn_changes(
        &changes,
        crate::core::CairnStageFilter::Ready,
        Some("onixresearch/kiln"),
        "cairn",
    );
    assert_eq!(ready_only.len(), 1);
    assert_eq!(
        ready_only.first().map(|c| c.change_id.as_str()),
        Some("add-cairn-ui")
    );

    let completed_only = crate::core::filter_cairn_changes(
        &changes,
        crate::core::CairnStageFilter::Completed,
        None,
        "",
    );
    assert_eq!(completed_only.len(), 1);
    assert_eq!(
        completed_only.first().map(|c| c.change_id.as_str()),
        Some("done-change")
    );

    let archived_only = crate::core::filter_cairn_changes(
        &changes,
        crate::core::CairnStageFilter::Archived,
        None,
        "",
    );
    assert_eq!(archived_only.len(), 1);
    assert_eq!(
        archived_only.first().map(|c| c.change_id.as_str()),
        Some("old-change")
    );
}

#[test]
fn parses_cairn_detail_and_validation_positive_and_negative() {
    let detail_val = serde_json::json!({
        "repository": "onixresearch/kiln",
        "change_id": "add-cairn-ui",
        "stage": "tasks",
        "archived": false,
        "proposal": "# Proposal\nWhy",
        "design": "# Design\nHow",
        "tasks": "- [x] Core\n- [ ] UI",
        "task_items": [
            {"index": 0, "done": true, "text": "Core"},
            {"index": 1, "done": false, "text": "UI"}
        ],
        "depends_on": ["base-api"],
        "specs": ["cairn-ui"]
    });
    let detail =
        crate::core::parse_cairn_detail_json(&detail_val).unwrap_or_else(|| unreachable!());
    assert_eq!(detail.task_items.len(), 2);
    assert_eq!(detail.depends_on, vec!["base-api".to_owned()]);
    assert_eq!(detail.specs, vec!["cairn-ui".to_owned()]);
    assert!(
        crate::core::parse_cairn_detail_json(&serde_json::json!({"repository": "a/b"})).is_none()
    );

    let validation_val = serde_json::json!({
        "repository": "onixresearch/kiln",
        "change_id": "add-cairn-ui",
        "passed": false,
        "stage": "tasks",
        "errors": ["Missing tasks checklist item"],
        "warnings": ["No design risks section"],
        "task_done": 1,
        "task_total": 2
    });
    let validation =
        crate::core::parse_cairn_validation_json(&validation_val).unwrap_or_else(|| unreachable!());
    assert!(!validation.passed);
    assert_eq!(validation.errors.len(), 1);
    assert_eq!(validation.warnings.len(), 1);
    assert!(
        crate::core::parse_cairn_validation_json(
            &serde_json::json!({"repository": "a/b", "change_id": "x"})
        )
        .is_none()
    );
}
