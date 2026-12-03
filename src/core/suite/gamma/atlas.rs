//! Merge-train status parsing, filtering, tone classification, and mutation summaries.

fn sample_merge_train_active_batch() -> serde_json::Value {
    serde_json::json!({
        "batch_id": "batch-7",
        "repository": "onixresearch/kiln",
        "target_branch": "dev",
        "base_sha": "deadbeef12345678",
        "entries": [
            {
                "pr_number": 101,
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "head_sha": "1111aaaa2222bbbb",
                "change_id": "chg-101",
                "author": "brittonr",
                "reviewed": true,
                "last_green_ms": 1000,
                "enqueued_at_ms": 1001
            }
        ],
        "planned_at_ms": 1002,
        "is_bisect_probe": false,
        "conflict_iterations": 0
    })
}

fn sample_merge_train_wire() -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "repository": "onixresearch/kiln",
        "target_branch": "dev",
        "target_base_sha": "deadbeef12345678",
        "paused": false,
        "paused_by": null,
        "paused_reason": null,
        "paused_at_ms": null,
        "active_batch": sample_merge_train_active_batch(),
        "bisect": {
            "root_batch_id": "batch-6",
            "base_sha": "deadbeef12345678",
            "phase": { "kind": "probing_left", "left": [], "right": [] },
            "deferred": []
        },
        "queue": [
            {
                "position": 1,
                "entry": {
                    "pr_number": 102,
                    "repository": "onixresearch/kiln",
                    "target_branch": "dev",
                    "head_sha": "abcdef0123456789",
                    "change_id": "chg-102",
                    "author": "brittonr",
                    "reviewed": true,
                    "last_green_ms": 2000,
                    "enqueued_at_ms": 2001
                }
            },
            {
                "position": 2,
                "pr_number": 103,
                "head_sha": "fedcba9876543210",
                "author": "alice",
                "status": "testing"
            }
        ],
        "metrics": {
            "enqueued_total": 5,
            "landed_total": 2,
            "auto_dequeued_sync_total": 1,
            "mechanical_autofix_total": 3,
            "logic_kickback_total": 1,
            "batch_ci_runs_total": 4,
            "bisect_ejected_total": 1,
            "interacting_pair_ejected_total": 0,
            "target_drift_invalidations_total": 0,
            "total_wait_ms": 9000,
            "conflict_iterations_total": 2
        }
    })
}

#[test]
fn parses_merge_train_status_wire_fields() {
    let wire = sample_merge_train_wire();
    let parsed =
        crate::core::parse_merge_train_status_json(&wire).unwrap_or_else(|| unreachable!());
    assert_eq!(parsed.schema_version, 1);
    assert_eq!(parsed.repository.as_deref(), Some("onixresearch/kiln"));
    assert_eq!(parsed.target_branch, "dev");
    assert_eq!(parsed.target_base_sha.as_deref(), Some("deadbeef12345678"));
    assert!(!parsed.paused);
    assert_eq!(parsed.active_batch_id.as_deref(), Some("batch-7"));
    assert_eq!(parsed.active_batch_prs, vec![101]);
    assert!(!parsed.active_batch_is_bisect);
    assert_eq!(parsed.bisect_phase.as_deref(), Some("probing_left"));
    assert_eq!(parsed.bisect_root_batch_id.as_deref(), Some("batch-6"));
    assert_eq!(parsed.queue.len(), 2);
    assert_eq!(parsed.metrics.enqueued_total, 5);
    assert_eq!(parsed.metrics.landed_total, 2);
    assert_eq!(parsed.metrics.mechanical_autofix_total, 3);
    assert_eq!(parsed.metrics.bisect_ejected_total, 1);
    assert_eq!(parsed.metrics.logic_kickback_total, 1);
}

#[test]
fn filters_merge_train_entries_and_classifies_tones() {
    let wire = sample_merge_train_wire();
    let parsed =
        crate::core::parse_merge_train_status_json(&wire).unwrap_or_else(|| unreachable!());

    let first = parsed.queue.first().unwrap_or_else(|| unreachable!());
    assert_eq!(first.position, 1);
    assert_eq!(first.pr_number, 102);
    assert_eq!(first.head_sha, "abcdef0123456789");
    assert_eq!(first.status, "queued");
    assert!(crate::core::merge_train_entry_matches_filter(first, "#102"));
    assert!(crate::core::merge_train_entry_matches_filter(
        first, "abcdef01"
    ));
    assert!(crate::core::merge_train_entry_matches_filter(
        first, "brittonr"
    ));
    assert!(!crate::core::merge_train_entry_matches_filter(
        first, "alice"
    ));

    let second = parsed.queue.get(1).unwrap_or_else(|| unreachable!());
    assert_eq!(second.position, 2);
    assert_eq!(second.pr_number, 103);
    assert_eq!(second.status, "testing");
    assert_eq!(
        crate::core::classify_merge_train_status_tone(&second.status),
        crate::core::SignalTone::Info
    );
    assert_eq!(
        crate::core::classify_merge_train_status_tone("landed"),
        crate::core::SignalTone::Success
    );
    assert_eq!(
        crate::core::classify_merge_train_status_tone("bisecting"),
        crate::core::SignalTone::Warning
    );
    assert_eq!(
        crate::core::classify_merge_train_status_tone("ejected"),
        crate::core::SignalTone::Danger
    );
    assert_eq!(
        crate::core::classify_merge_train_status_tone("queued"),
        crate::core::SignalTone::Queued
    );
}

#[test]
fn formats_merge_train_mutation_summaries() {
    let auth = crate::core::suite::test_peer_admin_auth();
    assert!(
        crate::core::PendingMutation::MergeTrainPause {
            witness: crate::core::prove_merge_train_pause(&auth, "alice", false)
                .unwrap_or_else(|_| unreachable!()),
            reason: Some("deploy window".to_owned()),
        }
        .summary()
        .contains("PAUSE")
    );
    assert!(
        crate::core::PendingMutation::MergeTrainResume {
            witness: crate::core::prove_merge_train_resume(&auth, "alice", true)
                .unwrap_or_else(|_| unreachable!()),
        }
        .summary()
        .contains("RESUME")
    );
    assert!(
        crate::core::PendingMutation::MergeTrainDequeue {
            witness: crate::core::prove_merge_train_dequeue(&auth, "alice", 102)
                .unwrap_or_else(|_| unreachable!()),
            reason: "flaky test".to_owned(),
            cancels_in_flight: false,
            active_batch_id: None,
        }
        .summary()
        .contains("PR #102")
    );
    let unwind_summary = crate::core::PendingMutation::MergeTrainDequeue {
        witness: crate::core::prove_merge_train_dequeue(&auth, "alice", 101)
            .unwrap_or_else(|_| unreachable!()),
        reason: "bad migration".to_owned(),
        cancels_in_flight: true,
        active_batch_id: Some("mtb-9f12c0".to_owned()),
    }
    .summary();
    assert!(unwind_summary.contains("CANCELS active batch"));
    assert!(unwind_summary.contains("PR #101"));
    assert!(
        crate::core::PendingMutation::MergeTrainFlush {
            witness: crate::core::prove_merge_train_flush(
                &auth,
                &kiln_fleet_core::action_witnesses::MergeTrainFlushInput {
                    paused: false,
                    has_active_batch: false,
                    has_bisect: false,
                    queued_len: 2,
                    has_target_base_sha: true,
                },
            )
            .unwrap_or_else(|_| unreachable!()),
            actor: Some("alice".to_owned()),
        }
        .summary()
        .contains("FLUSH")
    );
    assert!(
        crate::core::PendingMutation::MergeTrainReorder {
            witness: crate::core::prove_merge_train_reorder(
                &auth,
                &kiln_fleet_core::action_witnesses::MergeTrainReorderInput {
                    actor: "alice",
                    pr_number: 102,
                    current_position: Some(2),
                    new_position: 1,
                    queue_len: 3,
                },
            )
            .unwrap_or_else(|_| unreachable!()),
        }
        .summary()
        .contains("position #1")
    );
}

#[test]
fn rejects_malformed_merge_train_status_json() {
    assert_eq!(
        crate::core::parse_merge_train_status_json(&serde_json::json!({})),
        None
    );
    assert_eq!(
        crate::core::parse_merge_train_status_json(&serde_json::json!({
            "target_branch": "",
            "paused": false
        })),
        None
    );
    assert_eq!(
        crate::core::parse_merge_train_status_json(&serde_json::json!({
            "target_branch": "dev",
            "paused": "nope"
        })),
        None
    );
    assert_eq!(
        crate::core::parse_merge_train_status_json(&serde_json::json!({
            "target_branch": "dev",
            "paused": false,
            "queue": "not-an-array"
        })),
        None
    );
    assert_eq!(
        crate::core::parse_merge_train_status_json(&serde_json::json!({
            "target_branch": "dev",
            "paused": false,
            "metrics": "not-an-object"
        })),
        None
    );
}
