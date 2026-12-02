//! Work items, PR approvals, and tenant fairness fixtures.

const WORK_FIXTURE_COUNT: usize = 346;

pub(super) fn build_work_and_meta() -> (
    Vec<crate::core::WorkRow>,
    std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
) {
    let mut work = Vec::with_capacity(WORK_FIXTURE_COUNT);
    let mut work_meta = std::collections::BTreeMap::new();
    for i in 0..WORK_FIXTURE_COUNT {
        let (repo, slug) = super::repo_at(i);
        let title = format!(
            "[{slug}] Fix deterministic reconciliation edge case #{i:03} across multi-host merge train and cairn pipeline"
        );
        let is_blocked = i % 9 == 0;
        let is_exhausted = !is_blocked && i % 7 == 0;
        let is_interactive = i % 4 != 0;
        let i_u64 = u64::try_from(i).expect("index fits in u64");
        let priority = (10 + (i_u64 * 17) % 120).max(1);
        work.push(crate::core::WorkRow {
            repository: repo.to_owned(),
            title: title.clone(),
            priority,
            interactive: is_interactive,
            blocked: is_blocked,
            ..crate::core::WorkRow::default()
        });
        let key = crate::core::work_meta_key(repo, &title);
        if work_meta.len() < WORK_FIXTURE_COUNT {
            work_meta.insert(
                key,
                build_work_meta_item(i, slug, (is_blocked, is_exhausted, is_interactive)),
            );
        }
    }
    (work, work_meta)
}

fn build_work_meta_item(
    i: usize,
    slug: &str,
    flags: (bool, bool, bool),
) -> crate::core::WorkItemMeta {
    let (is_blocked, is_exhausted, is_interactive) = flags;
    let i_u64 = u64::try_from(i).expect("index fits in u64");
    let attempt_count = if is_exhausted {
        3
    } else {
        u32::try_from(i % 3).expect("remainder fits in u32")
    };
    crate::core::WorkItemMeta {
        identity: format!("work-{i:04}-abcdef123456"),
        work_id: format!("wrk_{i:04}_0196f8"),
        requested_outcome: Some(format!(
            "Ensure {slug} passes full cargo test + clippy + layout property suite without regressions"
        )),
        revision: Some(800 + i_u64),
        sources: vec![
            format!("cairn:{slug}-change-{i:03}"),
            "github:pr".to_owned(),
        ],
        exhausted: is_exhausted,
        attempt_count,
        budget_attempts: Some(3),
        dispatch_target: if is_blocked {
            "blocked".to_owned()
        } else if is_interactive {
            "fleet".to_owned()
        } else {
            "lattice".to_owned()
        },
        deferral_reason: is_blocked.then(|| "waiting on claim fence #1901".to_owned()),
        permitted_paths: vec![
            format!("crates/{slug}/src"),
            "docs/architecture.md".to_owned(),
        ],
        source_kind: "cairn".to_owned(),
        blocked_reasons: if is_blocked {
            vec!["dependency cairn-001 incomplete".to_owned()]
        } else {
            Vec::new()
        },
        has_server_budget: true,
        tenant: Some(if i % 2 == 0 {
            "britton".to_owned()
        } else {
            "onix-core-team".to_owned()
        }),
        owner: Some(if i % 3 == 0 {
            "britton".to_owned()
        } else {
            "swarm-worker".to_owned()
        }),
    }
}

pub(super) fn build_approvals() -> Vec<crate::core::PrApprovalView> {
    vec![
        crate::core::PrApprovalView {
            approval_id: "apr_0196f8e2a1".to_owned(),
            repository: "onixresearch/kiln".to_owned(),
            pull_request_number: 412,
            candidate_id: "cand_abcdef0123456789".to_owned(),
            revision: "a735b1466dd6d3011af1091ebcdc60e661e60572".to_owned(),
            author: "external-contributor-handle".to_owned(),
            status: "pending".to_owned(),
            decided_by: None,
            reason: None,
        },
        crate::core::PrApprovalView {
            approval_id: "apr_0196f8e2a2".to_owned(),
            repository: "onixresearch/kiln-cockpit-gui".to_owned(),
            pull_request_number: 89,
            candidate_id: "cand_9876543210fedcba".to_owned(),
            revision: "b6b245b611223344556677889900aabbccddeeff".to_owned(),
            author: "britton".to_owned(),
            status: "approved".to_owned(),
            decided_by: Some("britton".to_owned()),
            reason: Some("LGTM after Bombadil pass".to_owned()),
        },
    ]
}

pub(super) fn build_fairness() -> Result<kiln_fleet_core::wire_types::FairnessStatusDto, String> {
    serde_json::from_value(serde_json::json!({
        "total_attempt_slots": 36,
        "active_attempts": 22,
        "total_gpu_slots": 8,
        "active_gpu_slots": 5,
        "tenants": [
            { "tenant": "brittonr/kiln-fleet-sandbox", "weight": 2, "active_attempts": 6, "max_active_attempts": 16, "active_gpu_slots": 2, "max_gpu_slots": 4, "queued_work": 1, "dominant_share_pct": 38 },
            { "tenant": "onixcomputer/onix-core", "weight": 1, "active_attempts": 4, "max_active_attempts": 12, "active_gpu_slots": 1, "max_gpu_slots": 2, "queued_work": 105, "dominant_share_pct": 17 },
            { "tenant": "onixresearch/mantle", "weight": 1, "active_attempts": 3, "max_active_attempts": 8, "active_gpu_slots": 1, "max_gpu_slots": 2, "queued_work": 62, "dominant_share_pct": 13 },
            { "tenant": "onixresearch/noble-lang", "weight": 1, "active_attempts": 2, "max_active_attempts": 8, "active_gpu_slots": 1, "max_gpu_slots": 1, "queued_work": 56, "dominant_share_pct": 11 },
            { "tenant": "onixcomputer/onix-modules", "weight": 1, "active_attempts": 2, "max_active_attempts": 8, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 28, "dominant_share_pct": 6 },
            { "tenant": "onixresearch/kiln", "weight": 1, "active_attempts": 2, "max_active_attempts": 8, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 26, "dominant_share_pct": 6 },
            { "tenant": "brittonr/aspen", "weight": 1, "active_attempts": 1, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 23, "dominant_share_pct": 3 },
            { "tenant": "onixresearch/lattice", "weight": 1, "active_attempts": 1, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 22, "dominant_share_pct": 3 },
            { "tenant": "onixresearch/bounded-exec", "weight": 1, "active_attempts": 1, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 5, "dominant_share_pct": 3 },
            { "tenant": "onixresearch/cairn", "weight": 1, "active_attempts": 0, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 4, "dominant_share_pct": 0 },
            { "tenant": "onixresearch/rsi-lab", "weight": 1, "active_attempts": 0, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 11, "dominant_share_pct": 0 },
            { "tenant": "onixresearch/kiln-cockpit-gui", "weight": 1, "active_attempts": 0, "max_active_attempts": 6, "active_gpu_slots": 0, "max_gpu_slots": 1, "queued_work": 3, "dominant_share_pct": 0 }
        ]
    }))
    .map_err(|e| format!("fairness fixture json: {e}"))
}
