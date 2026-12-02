//! Shared JSON fixture builders for merge train status unit tests.

fn sample_active_batch_json() -> serde_json::Value {
    serde_json::json!({
        "batch_id": "mtb-9f12c0",
        "repository": "onixresearch/kiln",
        "target_branch": "dev",
        "base_sha": "a1b2c3d4e5f60000",
        "entries": [
            {
                "pr_number": 401,
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "head_sha": "1111222233334444",
                "change_id": "chg-401",
                "author": "britton",
                "reviewed": true,
                "last_green_ms": 20_000_000,
                "enqueued_at_ms": 20_100_000,
                "touched_paths": ["crates/kiln-fleet/src/api.rs", "Cargo.lock"],
                "fifo_skips": 0
            }
        ],
        "planned_at_ms": 20_200_000,
        "is_bisect_probe": true,
        "conflict_iterations": 2
    })
}

fn sample_bisect_json() -> serde_json::Value {
    serde_json::json!({
        "root_batch_id": "mtb-81a0",
        "base_sha": "a1b2c3d4e5f60000",
        "phase": {
            "kind": "pair_probe_second",
            "first": {
                "pr_number": 398,
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "head_sha": "aaaabbbbccccdddd",
                "change_id": null,
                "author": "bob",
                "reviewed": true,
                "last_green_ms": 20_000_000,
                "enqueued_at_ms": 20_000_100,
                "touched_paths": ["src/a.rs"],
                "fifo_skips": 0
            },
            "first_landed_sha": "e4d1c2b3a4f50000",
            "first_completed_at_ms": 20_300_000,
            "first_conflict_iterations": 1,
            "second": {
                "pr_number": 399,
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "head_sha": "bbbbccccddddeeee",
                "change_id": null,
                "author": "carol",
                "reviewed": true,
                "last_green_ms": 20_000_000,
                "enqueued_at_ms": 20_000_200,
                "touched_paths": ["src/b.rs"],
                "fifo_skips": 0
            }
        },
        "deferred": [
            {
                "pr_number": 400,
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "head_sha": "ccccddddeeeeffff",
                "change_id": null,
                "author": "dave",
                "reviewed": true,
                "last_green_ms": 20_000_000,
                "enqueued_at_ms": 20_000_300,
                "touched_paths": ["src/c.rs"],
                "fifo_skips": 0
            }
        ]
    })
}

fn sample_queue_json() -> serde_json::Value {
    serde_json::json!([
        {
            "position": 1,
            "entry": {
                "pr_number": 406,
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "head_sha": "dddd000011112222",
                "change_id": "chg-406",
                "author": "bob",
                "reviewed": true,
                "last_green_ms": 22_000_000,
                "enqueued_at_ms": 22_100_000,
                "touched_paths": ["crates/kiln-fleet/src/api.rs", "Cargo.lock", "generated/schema.json"],
                "fifo_skips": 0
            }
        },
        {
            "position": 2,
            "entry": {
                "pr_number": 407,
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "head_sha": "eeee000011112222",
                "change_id": "chg-407",
                "author": "alice",
                "reviewed": true,
                "last_green_ms": 15_000_000,
                "enqueued_at_ms": 22_200_000,
                "touched_paths": ["crates/kiln-fleet/src/api.rs", "Cargo.lock", "pnpm-lock.yaml"],
                "fifo_skips": 3
            }
        }
    ])
}

fn sample_metrics_json() -> serde_json::Value {
    serde_json::json!({
        "enqueued_total": 12,
        "landed_total": 8,
        "auto_dequeued_sync_total": 1,
        "mechanical_autofix_total": 4,
        "logic_kickback_total": 1,
        "batch_ci_runs_total": 10,
        "bisect_ejected_total": 2,
        "interacting_pair_ejected_total": 1,
        "target_drift_invalidations_total": 1,
        "total_wait_ms": 480_000,
        "conflict_iterations_total": 5,
        "conflict_aware_reorders_total": 7
    })
}

fn sample_policy_json() -> serde_json::Value {
    serde_json::json!({
        "grouping_mode": "conflict_aware",
        "max_batch_size": 4,
        "batch_wait_ms": 1_800_000,
        "green_window_ms": 28_800_000,
        "max_conflict_iterations": 3,
        "max_fifo_skips": 3,
        "allowlist_rules_count": 3,
        "allowlist_rules": [
            { "matcher": { "kind": "exact", "pattern": "Cargo.lock" }, "regenerator_id": "cargo-lock" },
            { "matcher": { "kind": "glob_suffix", "pattern": "*.yaml" }, "regenerator_id": "yaml-lock" },
            { "matcher": { "kind": "prefix", "pattern": "generated/" }, "regenerator_id": "codegen" }
        ]
    })
}

pub(super) fn sample_rich_merge_train_json() -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "repository": "onixresearch/kiln",
        "target_branch": "dev",
        "target_base_sha": "a1b2c3d4e5f60000",
        "paused": false,
        "active_batch": sample_active_batch_json(),
        "bisect": sample_bisect_json(),
        "queue": sample_queue_json(),
        "metrics": sample_metrics_json(),
        "policy": sample_policy_json(),
        "next_batch_preview": {
            "planned_prs": [406],
            "skipped_prs": [
                {
                    "pr_number": 407,
                    "overlapping_paths": ["crates/kiln-fleet/src/api.rs"],
                    "overlapping_prs": [406],
                    "fifo_skips": 3,
                    "is_barrier": true
                }
            ],
            "barrier_pr": 407,
            "wait_remaining_ms": 700_000,
            "flush_ready": false
        },
        "recent_events": [
            {
                "schema_version": 1,
                "kind": "batch_planned",
                "repository": "onixresearch/kiln",
                "target_branch": "dev",
                "timestamp_ms": 20_200_000,
                "batch_id": "mtb-9f12c0",
                "pr_numbers": [401],
                "conflicts": [{ "path": "Cargo.lock", "line": 42 }],
                "actor": "alice",
                "details": "planned batch"
            }
        ]
    })
}
