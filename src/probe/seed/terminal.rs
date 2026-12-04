//! Herdr panes, active attempts, operator presence, Slurm, and HC profile fixtures.

const PANE_FIXTURE_COUNT: usize = 8;

pub(super) fn build_panes_and_attempts() -> (
    Vec<crate::core::AttemptRow>,
    Vec<crate::core::PaneRow>,
    std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
) {
    let mut attempts = Vec::with_capacity(6);
    let mut panes = Vec::with_capacity(PANE_FIXTURE_COUNT);
    let mut pane_meta = std::collections::BTreeMap::new();
    for i in 0..PANE_FIXTURE_COUNT {
        let host = if i < 4 {
            "aspen3-gpu-cluster-node-us-east-01"
        } else {
            "britton-desktop-primary-workstation"
        };
        let pane_id = format!("pane-{i:02}");
        let ws = format!("ws-factory-{}", i / 2);
        let tab = format!("tab-swarm-{}", i % 2);
        let (repo, _) = super::repo_at(i);
        panes.push(crate::core::PaneRow {
            machine: host.to_owned(),
            pane_id: pane_id.clone(),
            command: format!("omp --workspace /home/brittonr/git/{repo}"),
            title: format!("agent-worker-{i:02} · running tests"),
            ..crate::core::PaneRow::default()
        });
        if pane_meta.len() < PANE_FIXTURE_COUNT {
            pane_meta.insert(
                crate::core::pane_meta_key(host, &pane_id),
                build_pane_meta_item(i, host, &pane_id, (&ws, &tab, repo)),
            );
        }
        if i < 5 {
            let i_u64 = u64::try_from(i).unwrap_or(0);
            attempts.push(crate::core::AttemptRow {
                attempt_id: format!("att_0196f8_{i:02}"),
                repository: repo.to_owned(),
                phase: if i == 0 {
                    "running".to_owned()
                } else {
                    "verifying".to_owned()
                },
                state: "running".to_owned(),
                machine: host.to_owned(),
                agent_name: format!("swarm-agent-long-name-{i:02}"),
                kind: "coding".to_owned(),
                fence: 1920 + i_u64,
                pane_id: Some(pane_id),
                workspace_id: Some(ws),
            });
        }
    }
    attempts.push(build_unlinked_attempt());
    (attempts, panes, pane_meta)
}

fn build_pane_meta_item(
    i: usize,
    host: &str,
    pane_id: &str,
    scope: (&str, &str, &str),
) -> crate::core::HerdrPaneMeta {
    let (ws, tab, repo) = scope;
    let i_u64 = u64::try_from(i).unwrap_or(0);
    crate::core::HerdrPaneMeta {
        machine: host.to_owned(),
        pane_id: pane_id.to_owned(),
        workspace_id: ws.to_owned(),
        tab_id: tab.to_owned(),
        agent_status: Some(match i % 4 {
            0 => "blocked".to_owned(),
            1 => "working".to_owned(),
            2 => "done".to_owned(),
            _ => "idle".to_owned(),
        }),
        agent: Some("omp".to_owned()),
        name: Some(format!("swarm-worker-{i:02}-verifier")),
        pane_label: Some(format!("pane-label-{i:02}")),
        cwd: Some(format!("/home/brittonr/git/{repo}")),
        foreground_cwd: Some(format!("/home/brittonr/git/{repo}")),
        focused: i == 0,
        seen: i != 0,
        terminal_title: Some(format!("omp: {repo}")),
        terminal_title_stripped: Some(format!("omp: {repo}")),
        scroll: Some(crate::core::HerdrScrollMetrics {
            offset_from_bottom: if i == 1 { 42 } else { 0 },
            max_offset_from_bottom: 500,
            viewport_rows: 25,
        }),
        revision: Some(900 + i_u64),
        terminal_id: Some(format!("term-{i:02}")),
        status_kind: i.is_multiple_of(4).then(|| "permission".to_owned()),
        status_msg: match i % 4 {
            0 => Some("Approve cargo clippy --workspace?".to_owned()),
            1 => Some("Running integration verification suite".to_owned()),
            _ => None,
        },
        status_progress: (i % 4 == 1).then_some(72),
        status_ms: Some(1_735_000_000_000_u64.saturating_sub(i_u64 * 45_000)),
        turn: Some(12 + i_u64),
        unseen_turns: Some(if i == 0 { 3 } else { 0 }),
        foreground_cmd: Some(if i.is_multiple_of(2) { "claude" } else { "omp" }.to_owned()),
        parent_pane_id: (i > 0).then(|| "pane-00".to_owned()),
        osc7501_reported: Some(i % 4 != 3),
        backend: Some(if i == 2 { "rex" } else { "hc" }.to_owned()),
        listening_ports: if i == 2 { vec![3000, 8095] } else { Vec::new() },
        resume_program: (i == 2).then(|| "claude".to_owned()),
        status_records_count: if i == 2 { Some(3) } else { Some(1) },
    }
}

fn build_unlinked_attempt() -> crate::core::AttemptRow {
    crate::core::AttemptRow {
        attempt_id: "att_unlinked_99".to_owned(),
        repository: "onixresearch/ultra-long-repository-name-stress-test".to_owned(),
        phase: "starting".to_owned(),
        state: "running".to_owned(),
        machine: "aspen3-gpu-cluster-node-us-east-01".to_owned(),
        agent_name: "unlinked-orchestrator-worker-99".to_owned(),
        kind: "verify".to_owned(),
        fence: 1999,
        pane_id: None,
        workspace_id: None,
    }
}

pub(super) fn build_presence(now_ms: u64) -> Vec<kiln_fleet_core::wire_types::PresenceEntryDto> {
    vec![
        kiln_fleet_core::wire_types::PresenceEntryDto {
            principal: "alice@onix.dev".to_owned(),
            machine_of_caller: "alice-laptop".to_owned(),
            view: "panes".to_owned(),
            target_machine: Some("aspen3-gpu-cluster-node-us-east-01".to_owned()),
            pane_id: Some("pane-00".to_owned()),
            repository: None,
            change_id: None,
            expires_ms: now_ms.saturating_add(60_000),
        },
        kiln_fleet_core::wire_types::PresenceEntryDto {
            principal: "bob@onix.dev".to_owned(),
            machine_of_caller: "bob-workstation".to_owned(),
            view: "cairn".to_owned(),
            target_machine: None,
            pane_id: None,
            repository: Some("onixresearch/kiln".to_owned()),
            change_id: Some("add-kiln-deterministic-fuzzer-pipeline-00".to_owned()),
            expires_ms: now_ms.saturating_add(60_000),
        },
    ]
}

pub(super) fn build_slurm_status(
    now_ms: u64,
) -> Result<kiln_fleet_core::wire_types::SlurmClusterStatusDto, String> {
    serde_json::from_value(serde_json::json!({
        "configured": true,
        "enabled": true,
        "cluster": "aspen-hpc-prod",
        "default_partition": "gpu-h100",
        "allowed_partitions": ["gpu-h100", "batch-cpu", "debug-fast"],
        "active_jobs": 4,
        "max_in_flight": 16,
        "cached_at_ms": now_ms,
        "partitions": [
            { "name": "gpu-h100", "state": "up", "nodes_total": 4, "nodes_idle": 2, "nodes_allocated": 2, "cpus_total": 256, "cpus_idle": 128, "gpus_total": 8, "gpus_idle": 3, "max_time_minutes": 1440 },
            { "name": "batch-cpu", "state": "up", "nodes_total": 8, "nodes_idle": 5, "nodes_allocated": 3, "cpus_total": 512, "cpus_idle": 320, "gpus_total": 0, "gpus_idle": 0, "max_time_minutes": 720 },
            { "name": "debug-fast", "state": "drain", "nodes_total": 2, "nodes_idle": 0, "nodes_allocated": 2, "cpus_total": 64, "cpus_idle": 0, "gpus_total": 0, "gpus_idle": 0, "max_time_minutes": 30 }
        ],
        "jobs": [
            {
                "correlation_id": "slurm-corr-0196f8aabbccdd",
                "external_ref": "slurm:48291",
                "name": "kiln-cairn-dag-verify-onixresearch-kiln",
                "partition": "gpu-h100",
                "state": "RUNNING",
                "phase": "running",
                "cpus": 16,
                "memory_mb": 32768,
                "gpus": 2,
                "elapsed_secs": 420,
                "time_limit_minutes": 120,
                "tenant": "britton"
            },
            {
                "correlation_id": "slurm-corr-0196f8eeff0011",
                "external_ref": "slurm:48292",
                "name": "noble-lang-gpu-lowering-property-sweep",
                "partition": "batch-cpu",
                "state": "PENDING",
                "phase": "pending",
                "cpus": 8,
                "memory_mb": 16384,
                "gpus": 0,
                "elapsed_secs": 0,
                "time_limit_minutes": 60,
                "tenant": "rsi-lab"
            }
        ],
        "error": null
    }))
    .map_err(|e| format!("slurm fixture json: {e}"))
}

pub(super) fn build_hc_connections(
    now_ms: u64,
) -> Result<Vec<kiln_fleet_core::wire_types::HcConnectionProfileDto>, String> {
    serde_json::from_value(serde_json::json!([
        {
            "id": crate::core::HC_ALL_CONNECTION_ID,
            "owner": "all",
            "label": "All Fleet Hosts",
            "scope": "all",
            "backend": "herdr",
            "active": true,
            "source": "builtin",
            "created_at_ms": 0
        },
        {
            "id": "hc-britton-local",
            "owner": "britton",
            "label": "britton-desktop-local",
            "scope": "user",
            "backend": "herdr",
            "socket_path": "/run/user/1000/herdr-core/daemon.sock",
            "herdr_machine": "britton-desktop",
            "machine": "britton-desktop-primary-workstation",
            "active": true,
            "source": "dynamic",
            "created_at_ms": now_ms
        },
        {
            "id": "hc-aspen3-gpu",
            "owner": "britton",
            "label": "aspen3-gpu-prod",
            "scope": "user",
            "backend": "herdr",
            "herdr_machine": "aspen3",
            "machine": "aspen3-gpu-cluster-node-us-east-01",
            "active": true,
            "source": "dynamic",
            "created_at_ms": now_ms
        }
    ]))
    .map_err(|e| format!("hc_connections fixture json: {e}"))
}
