//! Machine, claim, token, project, finalizer, and caller identity fixtures.

const CLAIM_FIXTURE_COUNT: usize = 10;

pub(super) fn build_machines() -> Vec<crate::core::MachineRow> {
    vec![
        build_aspen1_machine(),
        build_desktop_machine(),
        build_aspen3_machine(),
        build_aspen4_machine(),
    ]
}

fn build_aspen1_machine() -> crate::core::MachineRow {
    crate::core::MachineRow {
        name: "aspen1".to_owned(),
        health: "unavailable".to_owned(),
        draining: false,
        cpu_pct: None,
        mem_pct: None,
        gpu_pct: None,
        overloaded: false,
        free_slots: 0,
        cap_slots: 0,
        drift_state: Some("unknown".to_owned()),
        drift_detail: Some("missing machine spec".to_owned()),
        conditions: Vec::new(),
        pause_reason: None,
        taint_count: 0,
    }
}

fn build_desktop_machine() -> crate::core::MachineRow {
    crate::core::MachineRow {
        name: "britton-desktop-primary-workstation".to_owned(),
        health: "available".to_owned(),
        draining: false,
        cpu_pct: Some(42),
        mem_pct: Some(58),
        gpu_pct: Some(31),
        overloaded: false,
        free_slots: 6,
        cap_slots: 12,
        drift_state: Some("in_sync".to_owned()),
        drift_detail: Some("rev 48fa219c matches main generation 812".to_owned()),
        conditions: vec![
            condition("Ready", "True", 812, ""),
            condition("MemoryPressure", "False", 812, ""),
            condition("DiskPressure", "False", 812, ""),
            condition("NixDaemonHealthy", "True", 812, ""),
        ],
        pause_reason: None,
        taint_count: 0,
    }
}

fn build_aspen3_machine() -> crate::core::MachineRow {
    crate::core::MachineRow {
        name: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
        health: "available".to_owned(),
        draining: true,
        cpu_pct: Some(92),
        mem_pct: Some(88),
        gpu_pct: Some(97),
        overloaded: true,
        free_slots: 0,
        cap_slots: 16,
        drift_state: Some("drifted".to_owned()),
        drift_detail: Some(
            "generation 799 != target 812 (pending kernel + cuda-12.6 activation on reboot)"
                .to_owned(),
        ),
        conditions: vec![
            condition("Ready", "True", 799, ""),
            condition(
                "Degraded",
                "True",
                799,
                "gpu thermal throttling on device 1 (87C)",
            ),
            condition(
                "NixStorePressure",
                "True",
                799,
                "92% store usage — gc scheduled",
            ),
            condition("SlurmNodeOnline", "True", 799, ""),
            condition("HerdrDaemon", "True", 799, ""),
        ],
        pause_reason: Some(
            "operator paused during NixOS 25.05 GPU driver validation window".to_owned(),
        ),
        taint_count: 3,
    }
}

fn build_aspen4_machine() -> crate::core::MachineRow {
    crate::core::MachineRow {
        name: "aspen4-aarch64-builder-node".to_owned(),
        health: "unavailable".to_owned(),
        draining: false,
        cpu_pct: None,
        mem_pct: None,
        gpu_pct: None,
        overloaded: false,
        free_slots: 0,
        cap_slots: 8,
        drift_state: Some("degraded".to_owned()),
        drift_detail: Some("heartbeat missed 94s ago; tailscale peer unreachable".to_owned()),
        conditions: vec![condition(
            "Ready",
            "False",
            805,
            "heartbeat timeout exceeded 60s threshold",
        )],
        pause_reason: Some("auto-paused after 3 consecutive probe failures".to_owned()),
        taint_count: 2,
    }
}

fn condition(
    kind: &str,
    status: &str,
    generation: u64,
    reason: &str,
) -> crate::core::MachineConditionSummary {
    crate::core::MachineConditionSummary {
        kind: kind.to_owned(),
        status: status.to_owned(),
        observed_generation: Some(generation),
        reason: reason.to_owned(),
    }
}

pub(super) fn build_claims_and_meta(
    now_ms: u64,
) -> (
    Vec<crate::core::ClaimRow>,
    std::collections::BTreeMap<String, crate::core::ClaimItemMeta>,
) {
    let mut claims = Vec::with_capacity(CLAIM_FIXTURE_COUNT);
    let mut claim_meta = std::collections::BTreeMap::new();
    for i in 0..CLAIM_FIXTURE_COUNT {
        let (repo, _) = super::repo_at(i);
        let id = format!("claim-{i:03}-deadbeefcafebabe");
        let scope =
            format!("{repo} crates/kiln-web-service/src/components/module_{i:02}_subsystem");
        let ttl_offset_ms = match i % 3 {
            0 => 4 * 60 * 1_000,
            1 => 18 * 60 * 1_000,
            _ => 55 * 60 * 1_000,
        };
        let exp = now_ms.saturating_add(ttl_offset_ms);
        let fence_offset = u64::try_from(i).expect("index fits in u64");
        claims.push(crate::core::ClaimRow {
            identity: id.clone(),
            fence: 1900 + fence_offset,
            scope,
            holder: format!("antigravity on aspen3, session agy-session-{i:02}"),
            purpose: format!(
                "Implementing deterministic layout verification and property-based fuzzer pass #{i}"
            ),
            expires_ms: Some(exp),
            state: Some("open".to_owned()),
        });
        if claim_meta.len() < CLAIM_FIXTURE_COUNT {
            claim_meta.insert(
                id,
                crate::core::ClaimItemMeta {
                    expires_ms: Some(exp),
                    session: Some(format!("agy-session-{:02}", i % 4)),
                    tool: Some("antigravity".to_owned()),
                    host: Some("aspen3".to_owned()),
                },
            );
        }
    }
    (claims, claim_meta)
}

pub(super) fn build_tokens(now_ms: u64) -> Vec<crate::core::ApiTokenView> {
    vec![
        crate::core::ApiTokenView {
            token_id: "tok_0196f8e2a7b4c9d0e1f2a3b4c5d6e7f8".to_owned(),
            label: "britton-desktop-operator-primary".to_owned(),
            owner: "britton".to_owned(),
            role: "admin".to_owned(),
            allowed_repos: vec![
                "onixresearch/kiln".to_owned(),
                "onixresearch/kiln-cockpit-gui".to_owned(),
                "onixresearch/onix-core".to_owned(),
            ],
            created_ms: now_ms.saturating_sub(86_400_000),
            expires_ms: now_ms.saturating_add(86_400_000 * 30),
            revoked_at_ms: None,
        },
        crate::core::ApiTokenView {
            token_id: "tok_revoked_99112233445566778899".to_owned(),
            label: "old-ci-runner-token".to_owned(),
            owner: "ci-bot".to_owned(),
            role: "operator".to_owned(),
            allowed_repos: vec!["onixresearch/lattice-ci".to_owned()],
            created_ms: now_ms.saturating_sub(86_400_000 * 10),
            expires_ms: now_ms.saturating_add(86_400_000),
            revoked_at_ms: Some(now_ms.saturating_sub(3_600_000)),
        },
    ]
}

pub(super) fn build_projects(now_ms: u64) -> Vec<crate::core::ProjectRecordView> {
    super::REPOS
        .iter()
        .enumerate()
        .map(|(idx, (repo, slug))| crate::core::ProjectRecordView {
            repository: (*repo).to_owned(),
            project: (*slug).to_owned(),
            checkout: Some(format!("/home/brittonr/git/{repo}")),
            mode: if idx % 4 == 0 {
                "observed".to_owned()
            } else {
                "dispatchable".to_owned()
            },
            source: if idx < 5 {
                "static".to_owned()
            } else {
                "dynamic".to_owned()
            },
            enabled: idx != 13,
            cairn_detected: idx % 3 != 2,
            added_at_ms: now_ms
                .saturating_sub(u64::try_from(idx).expect("idx fits u64") * 3_600_000),
        })
        .collect()
}

pub(super) fn build_finalizers() -> (
    Vec<crate::core::FinalizerRow>,
    std::collections::BTreeMap<String, Vec<String>>,
) {
    let finalizers = vec![
        crate::core::FinalizerRow {
            attempt: "att_stuck_0196f8a1b2c3".to_owned(),
            phase: "finalizer_stuck".to_owned(),
            pending_count: 3,
            stuck_key: Some("worktree_pruned".to_owned()),
            last_error: Some("worktree lock held by stale pid 41920".to_owned()),
        },
        crate::core::FinalizerRow {
            attempt: "att_term_0196f8d4e5f6".to_owned(),
            phase: "terminating".to_owned(),
            pending_count: 1,
            stuck_key: None,
            last_error: None,
        },
    ];
    let mut pending_keys = std::collections::BTreeMap::new();
    pending_keys.insert(
        "att_stuck_0196f8a1b2c3".to_owned(),
        vec![
            "worktree_pruned".to_owned(),
            "claim_released".to_owned(),
            "herdr_pane_closed".to_owned(),
        ],
    );
    pending_keys.insert(
        "att_term_0196f8d4e5f6".to_owned(),
        vec!["artifact_flushed".to_owned()],
    );
    (finalizers, pending_keys)
}

pub(super) fn build_whoami() -> kiln_fleet_core::wire_types::CallerWhoamiDto {
    kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "britton@onix.dev".to_owned(),
        machine: "britton-desktop-primary-workstation".to_owned(),
        user_login: Some("britton@onix.dev".to_owned()),
        token_id: Some("tok_0196f8e2a7b4".to_owned()),
        role: kiln_fleet_core::tokens::TokenRole::Admin,
        allowed_repos: vec!["*".to_owned()],
        can_mutate_work: true,
        can_write_cairn: true,
        can_manage_projects: true,
        can_control_panes: true,
        is_admin: true,
    }
}
