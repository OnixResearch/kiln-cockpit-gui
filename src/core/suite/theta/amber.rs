//! Unit tests for Slurm Cairn DAG response parsing, work extraction, and form validation.

fn sample_slurm_cairn_dag_wave_json() -> serde_json::Value {
    serde_json::json!({
        "wave_id": "wave-20261201-01",
        "repository": "onixresearch/kiln",
        "agent_kind": "omp",
        "partition": "batch",
        "dry_run": false,
        "submitted_count": 2,
        "skipped_count": 1,
        "nodes": [
            {
                "change_id": "base-schema",
                "stage": "ready",
                "depends_on": [],
                "slurm_job_id": "1042",
                "correlation_id": "kiln-dag-1042",
                "dependency_expr": null,
                "skipped_reason": null
            },
            {
                "change_id": "cockpit-ui",
                "stage": "ready",
                "depends_on": ["base-schema"],
                "slurm_job_id": "1043",
                "correlation_id": "kiln-dag-1043",
                "dependency_expr": "afterok:1042",
                "skipped_reason": null
            },
            {
                "change_id": "draft-idea",
                "stage": "proposal",
                "depends_on": [],
                "slurm_job_id": null,
                "correlation_id": null,
                "dependency_expr": null,
                "skipped_reason": "not ready"
            }
        ]
    })
}

#[test]
fn slurm_cairn_dag_wave_parsing_and_notice() {
    let wave_json = sample_slurm_cairn_dag_wave_json();
    let wave = crate::core::parse_slurm_cairn_dag_launch_response_json(&wave_json)
        .unwrap_or_else(|| unreachable!());
    assert_eq!(wave.wave_id, "wave-20261201-01");
    assert_eq!(wave.submitted_count, 2);
    assert_eq!(wave.skipped_count, 1);
    assert_eq!(wave.nodes.len(), 3);
    assert_eq!(
        wave.nodes.get(1).and_then(|n| n.dependency_expr.as_deref()),
        Some("afterok:1042")
    );
    assert_eq!(
        wave.nodes.get(1).and_then(|n| n.slurm_job_id.as_deref()),
        Some("1043")
    );
    assert_eq!(
        crate::core::format_slurm_cairn_dag_launch_notice(&wave),
        "Launched Slurm DAG wave-20261201-01 on onixresearch/kiln (omp/batch): 2 submitted, 1 skipped"
    );
    let mut dry_wave = wave;
    dry_wave.dry_run = true;
    assert_eq!(
        crate::core::format_slurm_cairn_dag_launch_notice(&dry_wave),
        "Slurm DAG dry-run wave-20261201-01 on onixresearch/kiln (omp/batch): 2 planned, 1 skipped"
    );
    dry_wave.submitted_count = 0;
    assert_eq!(crate::core::slurm_cairn_dag_planned_count(&dry_wave), 2);
    assert_eq!(
        crate::core::format_slurm_cairn_dag_launch_notice(&dry_wave),
        "Slurm DAG dry-run wave-20261201-01 on onixresearch/kiln (omp/batch): 2 planned, 1 skipped"
    );
}

#[test]
fn extracts_cairn_change_id_from_work_rows() {
    let cairn_work = crate::core::WorkRow {
        priority: 50,
        repository: "onixresearch/noble-lang".to_owned(),
        title: "cairn:live-reference-lifetimes".to_owned(),
        blocked: false,
        interactive: false,
        ..crate::core::WorkRow::default()
    };
    assert_eq!(
        crate::core::extract_cairn_change_id_from_work(&cairn_work, None).as_deref(),
        Some("live-reference-lifetimes")
    );
    let non_cairn_work = crate::core::WorkRow {
        priority: 80,
        repository: "onixresearch/kiln".to_owned(),
        title: "Fix flaky unit test".to_owned(),
        blocked: false,
        interactive: true,
        ..crate::core::WorkRow::default()
    };
    assert_eq!(
        crate::core::extract_cairn_change_id_from_work(&non_cairn_work, None),
        None
    );
    let bad_cairn_work = crate::core::WorkRow {
        priority: 50,
        repository: "onixresearch/kiln".to_owned(),
        title: "cairn:../escape".to_owned(),
        blocked: false,
        interactive: false,
        ..crate::core::WorkRow::default()
    };
    assert_eq!(
        crate::core::extract_cairn_change_id_from_work(&bad_cairn_work, None),
        None
    );
}

#[test]
fn rejects_invalid_slurm_cairn_dag_responses_and_forms() {
    assert!(
        crate::core::parse_slurm_cairn_dag_launch_response_json(&serde_json::json!(null)).is_none()
    );
    assert!(
        crate::core::parse_slurm_cairn_dag_launch_response_json(
            &serde_json::json!({ "wave_id": "w1" })
        )
        .is_none()
    );

    let empty_form = crate::core::SlurmCairnDagForm::default();
    assert!(crate::core::build_slurm_cairn_dag_launch_request(&empty_form).is_err());

    let mut bad_agent = crate::core::SlurmCairnDagForm {
        repository: "onixresearch/kiln".to_owned(),
        agent_kind: "unknown-agent".to_owned(),
        ..crate::core::SlurmCairnDagForm::default()
    };
    assert!(crate::core::build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
    bad_agent.agent_kind = "claude".to_owned();
    bad_agent.partition = "bad partition!".to_owned();
    assert!(crate::core::build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
    bad_agent.partition = "compute".to_owned();
    bad_agent.cpus = "0".to_owned();
    assert!(crate::core::build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
    bad_agent.cpus = "999".to_owned();
    assert!(crate::core::build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
    bad_agent.cpus = "8".to_owned();
    bad_agent.root_change_id = Some("../escape".to_owned());
    assert!(crate::core::build_slurm_cairn_dag_launch_request(&bad_agent).is_err());
}

#[test]
fn serializes_slurm_cairn_dag_form_with_root() {
    let valid_form = crate::core::SlurmCairnDagForm {
        repository: "OnixResearch/kiln".to_owned(),
        root_change_id: Some("cairn-slurm-dag".to_owned()),
        agent_kind: "codex".to_owned(),
        partition: "compute".to_owned(),
        cpus: "8".to_owned(),
        dry_run: true,
        last_wave: None,
    };
    let req = crate::core::build_slurm_cairn_dag_launch_request(&valid_form)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(req.repository, "onixresearch/kiln");
    assert_eq!(req.root_change_id.as_deref(), Some("cairn-slurm-dag"));
    assert_eq!(req.agent_kind.as_deref(), Some("codex"));
    assert_eq!(req.partition.as_deref(), Some("compute"));
    assert_eq!(req.cpus, Some(8));
    assert!(req.dry_run);
    let serialized = serde_json::to_value(&req).unwrap_or_else(|_| unreachable!());
    assert_eq!(
        serialized
            .get("repository")
            .and_then(serde_json::Value::as_str),
        Some("onixresearch/kiln")
    );
    assert_eq!(
        serialized
            .get("root_change_id")
            .and_then(serde_json::Value::as_str),
        Some("cairn-slurm-dag")
    );
    assert_eq!(
        serialized
            .get("agent_kind")
            .and_then(serde_json::Value::as_str),
        Some("codex")
    );
    assert_eq!(
        serialized
            .get("partition")
            .and_then(serde_json::Value::as_str),
        Some("compute")
    );
    assert_eq!(
        serialized.get("cpus").and_then(serde_json::Value::as_u64),
        Some(8)
    );
    assert_eq!(
        serialized
            .get("dry_run")
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );
}

#[test]
fn serializes_slurm_cairn_dag_form_without_root() {
    let all_ready_form = crate::core::SlurmCairnDagForm {
        repository: "onixresearch/kiln".to_owned(),
        root_change_id: None,
        agent_kind: "agy".to_owned(),
        partition: "batch".to_owned(),
        cpus: "4".to_owned(),
        dry_run: false,
        last_wave: None,
    };
    let all_req = crate::core::build_slurm_cairn_dag_launch_request(&all_ready_form)
        .unwrap_or_else(|_| unreachable!());
    let all_json = serde_json::to_value(&all_req).unwrap_or_else(|_| unreachable!());
    assert!(all_json.get("root_change_id").is_none());
    assert_eq!(
        all_json
            .get("agent_kind")
            .and_then(serde_json::Value::as_str),
        Some("agy")
    );
    assert_eq!(
        all_json
            .get("partition")
            .and_then(serde_json::Value::as_str),
        Some("batch")
    );
    assert_eq!(
        all_json.get("dry_run").and_then(serde_json::Value::as_bool),
        Some(false)
    );
}
