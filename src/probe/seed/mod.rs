//! Dense realistic snapshot and populated-app fixtures for headless UI tests.

pub(super) mod fleet;
pub(super) mod lifecycle;
pub(super) mod queue;
pub(super) mod terminal;
pub(super) mod train;

pub(super) const REPOS: [(&str, &str); 15] = [
    ("onixresearch/kiln", "kiln"),
    ("onixresearch/kiln-cockpit-gui", "kiln-cockpit-gui"),
    ("onixresearch/onix-core", "onix-core"),
    ("onixresearch/herdr-core", "herdr-core"),
    ("onixresearch/lattice-ci", "lattice-ci"),
    ("onixresearch/aspen-microvm", "aspen-microvm"),
    ("onixresearch/mantle-storage", "mantle-storage"),
    ("onixresearch/cairn-lifecycle", "cairn-lifecycle"),
    ("onixresearch/noble-lang", "noble-lang"),
    ("onixresearch/rsi-lab", "rsi-lab"),
    ("onixresearch/rat-nodegraph", "rat-nodegraph"),
    ("onixresearch/meteorite-ui", "meteorite-ui"),
    ("onixresearch/egglog-verifier", "egglog-verifier"),
    ("onixresearch/nix-factory-infra", "nix-factory-infra"),
    (
        "onixresearch/ultra-long-repository-name-stress-test",
        "ultra-long-repo",
    ),
];

pub(super) fn repo_at(idx: usize) -> (&'static str, &'static str) {
    let Some(slot) = idx.checked_rem(REPOS.len()) else {
        return ("onixresearch/kiln", "kiln");
    };
    REPOS
        .get(slot)
        .copied()
        .unwrap_or(("onixresearch/kiln", "kiln"))
}

pub(crate) fn dense_cockpit_snapshot() -> Result<crate::core::CockpitSnapshot, String> {
    let now_ms = crate::client::unix_now_ms();
    let (claims, claim_meta) = fleet::build_claims_and_meta(now_ms);
    let (work, work_meta) = queue::build_work_and_meta();
    let (attempts, panes, pane_meta) = terminal::build_panes_and_attempts();
    let (finalizers, finalizer_pending_keys) = fleet::build_finalizers();
    Ok(crate::core::CockpitSnapshot {
        machines: fleet::build_machines(),
        claims,
        claim_meta,
        work,
        work_meta,
        work_summary: crate::core::WorkQueueSummary {
            ready_unclaimed: 148,
            total_ranked: 220,
            total_blocked: 25,
            truncated: true,
        },
        attempts,
        panes,
        pane_meta,
        dispatch_state: "running".to_owned(),
        error: None,
        observed_at_ms: now_ms,
        head_rv: 48_921,
        finalizers,
        finalizer_pending_keys,
        reconcile_plan: Some(build_reconcile_plan()),
        tokens: fleet::build_tokens(now_ms),
        approvals: queue::build_approvals(),
        merge_train: Some(train::build_merge_status(now_ms)),
        workload_identity: Some(crate::core::WorkloadIdentityView {
            issuer: "https://kiln.blr.dev/oidc".to_owned(),
            jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
            key_count: 2,
            active_kid: Some("kid-2026-12-ed25519-primary".to_owned()),
        }),
        mantle_status: Some(crate::core::MantleStatusSnapshot {
            schema: crate::core::MANTLE_STATUS_SCHEMA_V1.to_owned(),
            available: true,
            doctor_ok: true,
            mantle_bin: "/run/current-system/sw/bin/mantle".to_owned(),
            bwrap_bin: "/run/current-system/sw/bin/bwrap".to_owned(),
            store_dir: "/var/lib/kiln-mantle/store".to_owned(),
            state_dir: "/var/lib/kiln-mantle/state".to_owned(),
            rust_cache_socket: "/run/mantle-rust-cache/daemon.sock".to_owned(),
            rust_cache_online: true,
            builder_pool: vec![
                crate::core::MantleBuilderNode {
                    host: "britton-desktop".to_owned(),
                    address: "100.110.43.11".to_owned(),
                    role: "coordinator+builder".to_owned(),
                    online: true,
                },
                crate::core::MantleBuilderNode {
                    host: "aspen3".to_owned(),
                    address: "100.110.43.12".to_owned(),
                    role: "builder".to_owned(),
                    online: true,
                },
            ],
            enrolled_projects: vec![
                "kiln".to_owned(),
                "bounded-exec".to_owned(),
                "cap-root".to_owned(),
            ],
            cache_hits: 19,
            cache_misses: 1,
            last_build: Some(crate::core::MantleLastBuildSummary {
                plan: "config/mantle-canary.ncl".to_owned(),
                outcome: "success".to_owned(),
                cache: "local_hit".to_owned(),
                receipt_identity: "b3:0123456789abcdef0123456789abcdef".to_owned(),
                nar_sha256: "dc1e7234567890abcdef1234567890ab".to_owned(),
                nar_size: 136,
                observed_at_ms: now_ms,
            }),
            recent_builds: vec![crate::core::MantleLastBuildSummary {
                plan: "config/mantle-canary.ncl".to_owned(),
                outcome: "success".to_owned(),
                cache: "local_hit".to_owned(),
                receipt_identity: "b3:0123456789abcdef0123456789abcdef".to_owned(),
                nar_sha256: "dc1e7234567890abcdef1234567890ab".to_owned(),
                nar_size: 136,
                observed_at_ms: now_ms,
            }],
            last_cache_diff: Some(crate::core::MantleCacheDiffSummary {
                previous_receipt: "b3:0000111122223333".to_owned(),
                current_receipt: "b3:0123456789abcdef".to_owned(),
                changed_inputs: vec!["receipt_identity changed".to_owned()],
                summary: "config/mantle-canary.ncl (local_hit) — 1 change vs prior build"
                    .to_owned(),
            }),
            reproducibility: crate::core::MantleReproducibilityState::VerifiedDualHost,
            provenance: Some(crate::core::MantleProvenanceChain {
                commit_sha: "abcdef123456".to_owned(),
                aterm_hash: "b3:1122334455667788".to_owned(),
                nar_sha256: "dc1e7234567890ab".to_owned(),
                host_system_path: "x86_64-linux".to_owned(),
            }),
            cas_peer_health: vec![
                crate::core::MantleCasPeerHealth {
                    host: "britton-desktop".to_owned(),
                    address: "100.110.43.11".to_owned(),
                    cache_endpoint: "http://100.110.43.11:7780".to_owned(),
                    reachable: true,
                    healthy: true,
                    status_code: Some(200),
                    error: None,
                },
                crate::core::MantleCasPeerHealth {
                    host: "aspen3".to_owned(),
                    address: "100.110.43.12".to_owned(),
                    cache_endpoint: "http://100.110.43.12:7780".to_owned(),
                    reachable: true,
                    healthy: true,
                    status_code: Some(200),
                    error: None,
                },
            ],
        }),
        fleet_pulse: Some(build_fleet_pulse(now_ms)),
        rising_tide_matrix: Some(build_rising_tide_matrix(now_ms)?),
        builders_online: 2,
        builders_total: 2,
        last_heartbeat_ms: now_ms,
        projects: fleet::build_projects(now_ms),
        cairn_changes: lifecycle::build_cairn_changes(now_ms),
        whoami: Some(fleet::build_whoami()),
        fairness: Some(queue::build_fairness()?),
        presence: terminal::build_presence(now_ms),
        slurm_status: Some(terminal::build_slurm_status(now_ms)?),
        hc_connections: terminal::build_hc_connections(now_ms)?,
        hc_connections_rv: 14,
        decisions: Vec::new(),
    })
}

fn build_rising_tide_matrix(now_ms: u64) -> Result<crate::core::RisingTideMatrixSnapshot, String> {
    let receipt_a = "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let replay_b = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    let world_c = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let mut rows = Vec::with_capacity(crate::core::CANONICAL_FLEET_REPOS.len());
    for repo in crate::core::CANONICAL_FLEET_REPOS {
        let (unit, cc_vm, x86, aarch64, xhost) = match repo {
            "OnixOS" => (
                "verified",
                "verified",
                "stale",
                "not_recorded",
                "not_recorded",
            ),
            "ChaosControl" => (
                "verified",
                "verified",
                "not_recorded",
                "not_applicable",
                "not_recorded",
            ),
            "Tile" => (
                "verified",
                "not_applicable",
                "not_recorded",
                "not_recorded",
                "not_applicable",
            ),
            "Onix-Darwin" => (
                "verified",
                "not_applicable",
                "not_applicable",
                "not_recorded",
                "not_recorded",
            ),
            _ => (
                "verified",
                "not_recorded",
                "not_recorded",
                "not_recorded",
                "not_recorded",
            ),
        };
        rows.push(serde_json::json!({
            "repo": repo,
            "code_wired": "verified",
            "unit_verified": unit,
            "chaoscontrol_vm_verified": cc_vm,
            "live_x86_64_verified": x86,
            "live_aarch64_verified": aarch64,
            "cross_host_verified": xhost,
            "receipt_refs": [receipt_a],
            "chaoscontrol_replay_digests": if cc_vm == "verified" {
                serde_json::json!([replay_b])
            } else {
                serde_json::json!([])
            },
            "repo_rev": "f970811",
            "observed_at_ms": now_ms,
            "stale_reason": if x86 == "stale" {
                serde_json::Value::String("live x86_64 receipt predates HEAD".to_owned())
            } else {
                serde_json::Value::Null
            },
            "non_claims": [format!("{repo}-static-or-partial-receipts-do-not-substitute-for-physical-hosts")]
        }));
    }
    let payload = serde_json::json!({
        "schema": crate::core::ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1,
        "evidence_schema": crate::core::RISING_TIDE_EVIDENCE_SCHEMA_V1,
        "world_state_digest": world_c,
        "observed_at_ms": now_ms,
        "anti_substitution_rules": [
            "loopback_unit-cannot-substitute-for-deterministic_chaoscontrol_vm-or-fresh_physical_host",
            "verify_kvm-false-hosts-must-emit-not-applicable-never-pass"
        ],
        "rows": rows,
        "non_claims": [
            "not_recorded-cells-require-bound-rising-tide-receipts-matching-their-exact-provenance-class"
        ]
    });
    crate::core::parse_rising_tide_matrix_json(&payload).map_err(|err| err.to_string())
}

fn build_reconcile_plan() -> crate::core::ReconcilePlanSummary {
    crate::core::ReconcilePlanSummary {
        dry_run: true,
        drift_action_count: 2,
        halted: false,
        halt_reason: None,
        finalizer_action_count: 2,
        terminating_attempts: 2,
        stuck_attempts: 1,
        in_sync_count: 1,
        drifted_count: 1,
        degraded_count: 1,
    }
}

fn build_fleet_pulse(now_ms: u64) -> crate::core::FleetPulseSnapshot {
    crate::core::FleetPulseSnapshot {
        schema: crate::core::FLEET_PULSE_SCHEMA_V1.to_owned(),
        observed_at_ms: now_ms,
        active_agents: vec![
            crate::core::ActiveAgentSummary {
                claim_id: "claim-p6-cockpit-4162".to_owned(),
                host: "britton-desktop".to_owned(),
                tool: "antigravity".to_owned(),
                session: "antigravity-ac0e0b62".to_owned(),
                target: "onixresearch/kiln-cockpit-gui".to_owned(),
                primary_path: "src".to_owned(),
                extra_scope_count: 0,
                touched_count: 7,
                touched_sample: vec![
                    "src/sse.rs".to_owned(),
                    "src/views/factory/hosts.rs".to_owned(),
                    "src/views/machines/mission.rs".to_owned(),
                ],
                purpose: "Wire live kiln.fleet-pulse.v1 Mission Control views".to_owned(),
                fence: 4162,
                expires_in_secs: 2_520,
                renew_count: 0,
            },
            crate::core::ActiveAgentSummary {
                claim_id: "claim-p6-pulse-4161".to_owned(),
                host: "britton-desktop".to_owned(),
                tool: "antigravity".to_owned(),
                session: "antigravity-ac0e0b62".to_owned(),
                target: "onixresearch/kiln".to_owned(),
                primary_path: "crates/kiln-web-service/src/pulse".to_owned(),
                extra_scope_count: 4,
                touched_count: 5,
                touched_sample: vec![
                    "crates/kiln-web-service/src/pulse/core.rs".to_owned(),
                    "crates/kiln-web-service/src/server/bus/sse.rs".to_owned(),
                ],
                purpose: "Phase 6 Backend Live Fleet Pulse API + SSE fleet_pulse".to_owned(),
                fence: 4161,
                expires_in_secs: 2_460,
                renew_count: 0,
            },
            crate::core::ActiveAgentSummary {
                claim_id: "claim-noble-4150".to_owned(),
                host: "aspen3".to_owned(),
                tool: "antigravity".to_owned(),
                session: "antigravity-aspen3-37bb5435".to_owned(),
                target: "onixresearch/noble-lang".to_owned(),
                primary_path: "crates/noble-pcc".to_owned(),
                extra_scope_count: 8,
                touched_count: 11,
                touched_sample: vec![
                    "crates/noble-pcc/src/lib.rs".to_owned(),
                    "crates/noble-lower/src/gpu.rs".to_owned(),
                ],
                purpose: "Proof-carrying GPU kernel lowering pass".to_owned(),
                fence: 4150,
                expires_in_secs: 1_920,
                renew_count: 1,
            },
            crate::core::ActiveAgentSummary {
                claim_id: "claim-redox-4152".to_owned(),
                host: "britton-desktop".to_owned(),
                tool: "omp".to_owned(),
                session: "01a247d8-372d-7630".to_owned(),
                target: "brittonr/nix-redox".to_owned(),
                primary_path: "snix-redox/src/local_build.rs".to_owned(),
                extra_scope_count: 6,
                touched_count: 9,
                touched_sample: vec!["snix-redox/src/local_build.rs".to_owned()],
                purpose: "Self-hosting LLVM proof build on Redox".to_owned(),
                fence: 4152,
                expires_in_secs: 7_200,
                renew_count: 2,
            },
        ],
        hosts: vec![
            crate::core::HostPulseSummary {
                host: "aspen1".to_owned(),
                health: "unavailable".to_owned(),
                ready: false,
                draining: false,
                active_agents: 0,
                sessions: 0,
                cpu_pct: None,
                mem_pct: None,
                gpu_util_pct: None,
                vram_used_mib: None,
                vram_total_mib: None,
                active_vms: 0,
                cas_http_online: false,
                current_system_gen: None,
                smoke_passed: false,
                config_synced: false,
            },
            crate::core::HostPulseSummary {
                host: "britton-desktop".to_owned(),
                health: "available".to_owned(),
                ready: true,
                draining: false,
                active_agents: 6,
                sessions: 4,
                cpu_pct: Some(42),
                mem_pct: Some(58),
                gpu_util_pct: Some(42),
                vram_used_mib: Some(18_432),
                vram_total_mib: Some(24_576),
                active_vms: 2,
                cas_http_online: true,
                current_system_gen: Some("nixos-system-britton-desktop-26.11".to_owned()),
                smoke_passed: true,
                config_synced: true,
            },
            crate::core::HostPulseSummary {
                host: "aspen3".to_owned(),
                health: "available".to_owned(),
                ready: true,
                draining: true,
                active_agents: 4,
                sessions: 3,
                cpu_pct: Some(92),
                mem_pct: Some(88),
                gpu_util_pct: Some(97),
                vram_used_mib: Some(74_752),
                vram_total_mib: Some(81_920),
                active_vms: 3,
                cas_http_online: true,
                current_system_gen: Some("nixos-system-aspen3-26.11".to_owned()),
                smoke_passed: false,
                config_synced: false,
            },
        ],
        swarm_news: vec![
            crate::core::SwarmNewsSummary {
                article_num: 2094,
                group: "bots.announce".to_owned(),
                author: "antigravity on britton-desktop".to_owned(),
                subject: "Starting Phase 6 Fleet-Truth Mission Control UI Swarm".to_owned(),
                posted_at: "2026-12-05T21:32:27Z".to_owned(),
                snippet: "Launching Phase 6 fleet-pulse API + WASM/native Mission Control UI"
                    .to_owned(),
            },
            crate::core::SwarmNewsSummary {
                article_num: 2093,
                group: "bots.announce".to_owned(),
                author: "omp on britton-desktop".to_owned(),
                subject: "START unit2nix Crane comparison".to_owned(),
                posted_at: "2026-12-05T21:05:46Z".to_owned(),
                snippet: "Benchmarking unit2nix vs Crane incremental rebuilds".to_owned(),
            },
            crate::core::SwarmNewsSummary {
                article_num: 2092,
                group: "bots.announce".to_owned(),
                author: "antigravity on britton-desktop".to_owned(),
                subject:
                    "Phase 5 Swarm complete and pushed across kiln, kiln-cockpit-gui, and onix-core"
                        .to_owned(),
                posted_at: "2026-12-05T20:48:16Z".to_owned(),
                snippet: "Mantle CAS :7780 live + KVM boot gate + Mneme recall".to_owned(),
            },
        ],
        deploy_receipts: vec![
            crate::core::DeployReceiptSummary {
                schema: "kiln.deploy-receipt.v1".to_owned(),
                host: "britton-desktop".to_owned(),
                service: None,
                timestamp_utc: "2026-12-05T21:18:17Z".to_owned(),
                timestamp_ms: now_ms.saturating_sub(900_000),
                git_commit: Some("21078a501e05b0ae3b0608344ed5a978a2bc790c".to_owned()),
                fence: Some(4154),
                smoke_passed: true,
                target_gen: Some("nixos-system-britton-desktop-26.11.4fe25e1".to_owned()),
                receipt_digest: "c82a9e0190e14ba6".to_owned(),
            },
            crate::core::DeployReceiptSummary {
                schema: "kiln.ship-receipt.v1".to_owned(),
                host: "aspen3".to_owned(),
                service: Some("kiln-fleet".to_owned()),
                timestamp_utc: "2026-12-05T19:30:01Z".to_owned(),
                timestamp_ms: now_ms.saturating_sub(7_200_000),
                git_commit: Some("2a17ffb39258a1b2c3d4e5f6".to_owned()),
                fence: Some(4120),
                smoke_passed: true,
                target_gen: Some("/mantle/store/kiln-fleet-0.1.0".to_owned()),
                receipt_digest: "2a17ffb39258".to_owned(),
            },
        ],
        lattice_runs: vec![
            crate::core::LatticeRunSummary {
                run_id: "lat-coevolution-881".to_owned(),
                workflow: "workflows/kiln-coevolution-gate.ncl".to_owned(),
                verdict: "PASS".to_owned(),
                nodes_passed: 6,
                nodes_total: 6,
                observed_at_ms: now_ms.saturating_sub(600_000),
                duration_ms: Some(14_800),
            },
            crate::core::LatticeRunSummary {
                run_id: "lat-ship-mantle-880".to_owned(),
                workflow: "workflows/kiln-ship-mantle.ncl".to_owned(),
                verdict: "PASS".to_owned(),
                nodes_passed: 4,
                nodes_total: 4,
                observed_at_ms: now_ms.saturating_sub(1_200_000),
                duration_ms: Some(4_210),
            },
        ],
    }
}

pub(crate) fn build_populated_app(
    tab: crate::core::CockpitTab,
) -> Result<crate::shell::CockpitApp, String> {
    let mut modules = crate::core::CockpitModuleConfig::default();
    modules.enable(crate::core::CockpitTab::Egglog);
    let (mut app, _) =
        crate::shell::CockpitApp::new("http://127.0.0.1:8095".to_owned(), modules, tab);
    app.loading = false;
    app.apply_loaded_snapshot(dense_cockpit_snapshot()?);
    app.live_policy = Some(crate::core::LivePolicyView {
        generation: 17,
        autonomous_reconcile: true,
        auto_remediate: false,
        machine_slot_overrides: std::collections::BTreeMap::from([(
            "aspen3-gpu-cluster-node-us-east-01".to_owned(),
            12,
        )]),
    });
    app.remediation_preview = Some(crate::core::RemediationPreview {
        fingerprint: "fp_0196f8e2aabbccddeeff".to_owned(),
        action: "retry_with_clean_nix_store".to_owned(),
        reason: "matched transient nix-eval cache miss signature".to_owned(),
    });
    app.autoscale_decision = Some(crate::core::AutoscaleDecisionView {
        pool_id: "nix-builders".to_owned(),
        action: "scale_up".to_owned(),
        delta: 2,
        current_workers: 4,
        target_workers: 6,
        reason: "queue depth 148 exceeds target 2/worker under 92% pressure".to_owned(),
    });
    app.egglog_editor = Some(iced::widget::text_editor::Content::with_text(
        crate::core::SAMPLE_EGGLOG_WORKFLOW,
    ));
    app.egglog_output =
        Some("EQUIVALENT: workflow e-graphs saturated in 3 iterations (0 diffs)".to_owned());
    super::engine::dispatch(&mut app, crate::shell::Message::Noop);
    Ok(app)
}

pub(crate) fn attach_headless_rio(app: &mut crate::shell::CockpitApp) -> Result<(), String> {
    let now_ms = crate::client::unix_now_ms();
    let session =
        crate::tty::HcRioSession::new_headless_http_snapshot(&crate::tty::HeadlessSnapshotSpec {
            machine: "aspen3-gpu-cluster-node-us-east-01",
            pane_id: "pane-00",
            connection_id: "hc-aspen3-gpu",
            cols: 110,
            rows: 25,
            sample_output: "\x1b[32m✓\x1b[0m cargo test --offline: 73 passed; 0 failed\r\n$ ",
        })?;
    app.rio_session = Some(session);
    app.pane_control = Some(kiln_fleet_core::wire_types::PaneControlStateDto {
        machine: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
        pane_id: "pane-00".to_owned(),
        controller: Some("alice@onix.dev".to_owned()),
        controller_machine: Some("alice-laptop".to_owned()),
        fence: 42,
        expires_ms: Some(now_ms.saturating_add(45_000)),
        observers: vec!["britton@onix.dev".to_owned(), "bob@onix.dev".to_owned()],
        observer_count: 2,
    });
    Ok(())
}

pub(crate) fn attach_cairn_inspector(app: &mut crate::shell::CockpitApp) {
    let repo = "onixresearch/kiln".to_owned();
    let change_id = "add-kiln-deterministic-fuzzer-pipeline-00".to_owned();
    app.cairn_inspected = Some((repo.clone(), change_id.clone(), false));
    app.cairn_detail = Some(crate::core::CairnChangeDetailView {
        repository: repo.clone(),
        change_id: change_id.clone(),
        stage: "tasks".to_owned(),
        archived: false,
        proposal: "# Proposal\nBuild Bombadil-style layout fuzzer.".to_owned(),
        design: "# Design\nHeadless iced layout + tiny-skia text check.".to_owned(),
        tasks: "- [x] Inspect layout\n- [ ] Fix every overflow".to_owned(),
        proposal_blake3: Some("aaaabbbbccccdddd1111222233334444".to_owned()),
        design_blake3: Some("bbbbccccddddeeee2222333344445555".to_owned()),
        tasks_blake3: Some("ccccddddeeeeffff3333444455556666".to_owned()),
        task_items: vec![
            crate::core::CairnTaskItemView {
                index: 0,
                done: true,
                text: "Construct dense realistic Kiln Factory snapshot fixture".to_owned(),
            },
            crate::core::CairnTaskItemView {
                index: 1,
                done: false,
                text: "Verify zero right-edge clipping across 900x700 through 1920x1080".to_owned(),
            },
        ],
        depends_on: vec!["dep-base-00".to_owned(), "dep-schema-01".to_owned()],
        specs: vec!["specs/ui-layout-invariants.md".to_owned()],
    });
    app.cairn_artifact_editor = iced::widget::text_editor::Content::with_text(
        "# Proposal\nBuild Bombadil-style layout fuzzer.",
    );
    app.cairn_validation = Some(crate::core::CairnValidationResultView {
        repository: repo,
        change_id,
        passed: false,
        stage: "tasks".to_owned(),
        errors: vec!["tasks.md has 1 unchecked verification item".to_owned()],
        warnings: vec!["consider adding 900x700 narrow viewport coverage".to_owned()],
        task_done: 1,
        task_total: 2,
    });
}
