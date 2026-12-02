//! Unit tests for pass-2 typed mutation validators (positive and negative).

const TEST_HEX_ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn pass2_machine_and_claim_mutation_validators() {
    assert!(crate::core::build_drain_machine_request("aspen3", true).is_ok());
    assert!(crate::core::build_drain_machine_request("../etc/passwd", true).is_err());
    assert!(crate::core::build_pause_machine_request("aspen3", "kernel update").is_ok());
    assert!(crate::core::build_pause_machine_request("aspen3", "   ").is_err());
    assert!(crate::core::build_pause_machine_request("aspen3", "bad\nreason").is_err());
    assert!(crate::core::build_pause_machine_request("BAD/HOST", "ok").is_err());
    assert!(crate::core::build_resume_machine_request("aspen3").is_ok());
    assert!(crate::core::build_resume_machine_request("aspen3?x=1").is_err());

    let (path, body, mins) = crate::core::build_renew_claim_request(TEST_HEX_ID, 42, "aspen3 .")
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(path, format!("/claims/{TEST_HEX_ID}/renew"));
    assert_eq!(mins, 30);
    assert_eq!(
        body.get("lease_minutes")
            .and_then(serde_json::Value::as_u64),
        Some(30)
    );
    assert!(crate::core::build_renew_claim_request("not-hex", 1, "aspen3 .").is_err());
    assert!(crate::core::build_release_claim_request(TEST_HEX_ID, 42).is_ok());
    assert!(crate::core::build_release_claim_request("bad/id", 42).is_err());

    assert!(
        crate::core::check_claim_mutation_outcome(
            "renewed",
            &serde_json::json!({"outcome": "renewed"})
        )
        .is_ok()
    );
    assert!(
        crate::core::check_claim_mutation_outcome("renewed", &serde_json::json!({"fence": 43}))
            .is_ok()
    );
    assert!(
        crate::core::check_claim_mutation_outcome(
            "renewed",
            &serde_json::json!({"outcome": {"stale_fence": {"expected": 42, "current": 43}}})
        )
        .is_err()
    );
    assert!(
        crate::core::check_claim_mutation_outcome(
            "released",
            &serde_json::json!({"outcome": "not_found"})
        )
        .is_err()
    );
}

#[test]
fn pass2_finalizer_attempt_token_approval_and_reload_validators() {
    assert!(
        crate::core::build_force_clear_request("att_01", "worktree_pruned", "verified").is_ok()
    );
    assert!(
        crate::core::build_force_clear_request("att?bad=1", "worktree_pruned", "verified").is_err()
    );
    assert!(crate::core::build_attempt_prompt_request(TEST_HEX_ID, "check logs").is_ok());
    assert!(crate::core::build_attempt_prompt_request("bad", "check logs").is_err());
    assert!(crate::core::build_attempt_interrupt_request(TEST_HEX_ID).is_ok());
    assert!(crate::core::build_attempt_interrupt_request("../x").is_err());
    assert!(crate::core::build_revoke_token_request("tok_abc-123").is_ok());
    assert!(crate::core::build_revoke_token_request("tok/bad").is_err());
    assert!(
        crate::core::build_decide_pr_approval_request("appr_1", "cand-1", true, Some("lgtm"))
            .is_ok()
    );
    assert!(crate::core::build_decide_pr_approval_request("appr?1", "cand-1", true, None).is_err());
    assert!(crate::core::build_decide_pr_approval_request("appr_1", "   ", true, None).is_err());
    assert!(
        crate::core::build_reload_config_payload(
            Some(&("aspen3".to_owned(), 4)),
            Some(true),
            None,
            false,
        )
        .is_ok()
    );
    assert!(
        crate::core::build_reload_config_payload(
            Some(&("aspen3".to_owned(), crate::core::MAX_MACHINE_SLOT_CAP + 1)),
            None,
            None,
            false,
        )
        .is_err()
    );
}

#[test]
fn pass2_remediation_apply_payload_validators() {
    assert!(
        crate::core::build_remediate_apply_payload(&crate::core::RemediateApplySpec {
            repository: "onixresearch/kiln",
            branch: "main",
            revision: "abcdef1234",
            candidate_id: "cand-1",
            gate_name: "clippy",
            error_summary: "lint failed",
        })
        .is_ok()
    );
    assert!(
        crate::core::build_remediate_apply_payload(&crate::core::RemediateApplySpec {
            repository: "bad-repo",
            branch: "main",
            revision: "abcdef1",
            candidate_id: "c",
            gate_name: "",
            error_summary: "err",
        })
        .is_err()
    );
    assert!(
        crate::core::build_remediate_apply_payload(&crate::core::RemediateApplySpec {
            repository: "onixresearch/kiln",
            branch: "main",
            revision: "abcdef1",
            candidate_id: "c",
            gate_name: "",
            error_summary: "   ",
        })
        .is_err()
    );
}

#[test]
fn pass2_merge_train_enqueue_and_reorder_validators() {
    let paths = ["crates/kiln-fleet".to_owned()];
    assert!(
        crate::core::build_merge_train_enqueue_payload(&crate::core::MergeTrainEnqueueSpec {
            pr_number: 410,
            repository: "onixresearch/kiln",
            target_branch: "dev",
            head_sha: "abcdef1234",
            change_id: Some("change-1"),
            author: "britton",
            is_reviewed: true,
            last_green_ms: Some(1_000),
            touched_paths: &paths,
            actor: Some("britton"),
        })
        .is_ok()
    );
    assert!(
        crate::core::build_merge_train_enqueue_payload(&crate::core::MergeTrainEnqueueSpec {
            pr_number: 410,
            repository: "onixresearch/kiln",
            target_branch: "dev",
            head_sha: "zzzzzzz",
            change_id: None,
            author: "britton",
            is_reviewed: true,
            last_green_ms: Some(1_000),
            touched_paths: &[],
            actor: Some("britton"),
        })
        .is_err()
    );
    assert!(
        crate::core::build_merge_train_enqueue_payload(&crate::core::MergeTrainEnqueueSpec {
            pr_number: 410,
            repository: "onixresearch/kiln",
            target_branch: "dev branch",
            head_sha: "abcdef1",
            change_id: None,
            author: "britton",
            is_reviewed: true,
            last_green_ms: Some(1_000),
            touched_paths: &[],
            actor: Some("britton"),
        })
        .is_err()
    );
    assert!(crate::core::build_merge_train_reorder_payload(410, 1, Some("anonymous")).is_err());
}

#[test]
fn pass2_slurm_and_compute_scale_validators() {
    let mut slurm_form = crate::core::SlurmSubmitForm {
        partition: "batch".to_owned(),
        cpus: "4".to_owned(),
        mem_mb: "8192".to_owned(),
        gpus: "0".to_owned(),
        time_min: "30".to_owned(),
        command: "echo ok".to_owned(),
    };
    assert!(crate::core::build_slurm_submit_request(&slurm_form, None).is_ok());
    slurm_form.command = vec!["arg"; crate::core::MAX_SLURM_COMMAND_ARGS + 1].join(" ");
    assert!(crate::core::build_slurm_submit_request(&slurm_form, None).is_err());

    let good_scale = crate::core::ComputeScaleInput {
        pool_id: "nix-builders",
        provider: "slurm",
        min_workers: 1,
        max_workers: 8,
        queue_depth: 4,
        active_workers: 2,
        idle_workers: 0,
        pressure_permille: 500,
    };
    assert!(crate::core::validate_compute_scale_input(&good_scale).is_ok());
    let bad_scale = crate::core::ComputeScaleInput {
        pool_id: "bad pool",
        ..good_scale
    };
    assert!(crate::core::validate_compute_scale_input(&bad_scale).is_err());
}
