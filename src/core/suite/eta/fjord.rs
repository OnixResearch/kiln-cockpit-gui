//! Unit tests for Slurm status parsing, submit/cancel validation, RBAC, and compute provider.

fn sample_slurm_status_json() -> serde_json::Value {
    serde_json::json!({
        "configured": true,
        "enabled": true,
        "cluster": "aspen-hpc",
        "default_partition": "gpu",
        "allowed_partitions": ["gpu", "cpu"],
        "active_jobs": 2,
        "max_in_flight": 16,
        "cached_at_ms": 9_000,
        "partitions": [
            {
                "name": "gpu",
                "state": "up",
                "nodes_idle": 3,
                "nodes_allocated": 1,
                "nodes_total": 4,
                "cpus_idle": 192,
                "cpus_total": 256,
                "gpus_idle": 24,
                "gpus_total": 32,
                "max_time_minutes": 1440
            }
        ],
        "jobs": [
            {
                "correlation_id": "0123456789abcdef0123456789abcdef",
                "external_ref": "slurm:4821",
                "name": "kiln-train",
                "partition": "gpu",
                "state": "RUNNING",
                "phase": "running",
                "cpus": 8,
                "memory_mb": 32768,
                "gpus": 2,
                "tenant": "alice",
                "elapsed_secs": 725,
                "time_limit_minutes": 120
            }
        ]
    })
}

#[test]
fn slurm_compute_provider_and_scale_payload() {
    assert_eq!(
        crate::core::compute_provider_wire_str(
            kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm
        ),
        "slurm"
    );
    assert_eq!(
        crate::core::compute_provider_label(
            kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm
        ),
        "SLURM"
    );
    assert_eq!(
        crate::core::parse_compute_provider_kind("slurm"),
        Ok(kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm)
    );
    assert!(crate::core::parse_compute_provider_kind("unknown_backend").is_err());

    let scale_payload = crate::core::build_compute_scale_payload(&crate::core::ComputeScaleInput {
        pool_id: "gpu-slurm",
        provider: crate::core::compute_provider_wire_str(
            kiln_fleet_core::autoscaler::ComputeProviderKind::Slurm,
        ),
        min_workers: 1,
        max_workers: 8,
        queue_depth: 12,
        active_workers: 2,
        idle_workers: 0,
        pressure_permille: 650,
    });
    assert_eq!(
        scale_payload
            .pointer("/spec/provider")
            .and_then(serde_json::Value::as_str),
        Some("slurm")
    );
    assert_eq!(
        scale_payload
            .pointer("/spec/pool_id")
            .and_then(serde_json::Value::as_str),
        Some("gpu-slurm")
    );
}

#[test]
fn slurm_cluster_status_parsing_and_tone_formatting() {
    let status_json = sample_slurm_status_json();
    let status =
        crate::core::parse_slurm_status_json(&status_json).unwrap_or_else(|| unreachable!());
    assert!(status.configured);
    assert!(status.enabled);
    assert_eq!(status.cluster.as_deref(), Some("aspen-hpc"));
    assert_eq!(status.active_jobs, 2);
    assert_eq!(status.max_in_flight, 16);
    assert_eq!(status.partitions.len(), 1);
    assert_eq!(status.jobs.len(), 1);
    assert_eq!(
        crate::core::classify_slurm_partition_tone("up"),
        crate::core::SignalTone::Success
    );
    assert_eq!(
        crate::core::classify_slurm_partition_tone("drain"),
        crate::core::SignalTone::Warning
    );
    assert_eq!(
        crate::core::classify_slurm_partition_tone("down"),
        crate::core::SignalTone::Danger
    );
    assert_eq!(
        crate::core::classify_slurm_phase_tone("running"),
        crate::core::SignalTone::Success
    );
    assert_eq!(
        crate::core::classify_slurm_phase_tone("pending"),
        crate::core::SignalTone::Queued
    );
    assert_eq!(
        crate::core::classify_slurm_phase_tone("failed"),
        crate::core::SignalTone::Danger
    );
    assert_eq!(
        crate::core::format_slurm_elapsed_limit(Some(725), Some(120)),
        "12m05s / 2h"
    );
    assert_eq!(crate::core::format_slurm_max_time(Some(1440)), "1d");
    assert_eq!(crate::core::format_slurm_max_time(None), "UNLIMITED");
}

#[test]
fn slurm_submit_request_validation_and_wire_codec() {
    let valid_form = crate::core::SlurmSubmitForm {
        partition: "gpu".to_owned(),
        cpus: "8".to_owned(),
        mem_mb: "16384".to_owned(),
        gpus: "2".to_owned(),
        time_min: "90".to_owned(),
        command: "nix build .#train".to_owned(),
    };
    let req = crate::core::build_slurm_submit_request(&valid_form, Some(55))
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(req.partition, "gpu");
    assert_eq!(req.cpus, 8);
    assert_eq!(req.memory_mb, 16_384);
    assert_eq!(req.gpus, 2);
    assert_eq!(req.time_limit_minutes, 90);
    assert_eq!(req.command, vec!["nix", "build", ".#train"]);
    assert_eq!(req.expected_rv, Some(55));
    let wire = serde_json::to_string(&req).unwrap_or_default();
    assert_eq!(
        serde_json::from_str::<kiln_fleet_core::wire_types::SlurmSubmitRequest>(&wire).ok(),
        Some(req)
    );

    let mut bad = valid_form.clone();
    bad.partition = "bad partition!".to_owned();
    assert!(crate::core::build_slurm_submit_request(&bad, None).is_err());

    let mut zero_cpu = valid_form.clone();
    zero_cpu.cpus = "0".to_owned();
    assert!(crate::core::build_slurm_submit_request(&zero_cpu, None).is_err());

    let mut low_mem = valid_form.clone();
    low_mem.mem_mb = "64".to_owned();
    assert!(crate::core::build_slurm_submit_request(&low_mem, None).is_err());

    let mut empty_cmd = valid_form;
    empty_cmd.command = "   ".to_owned();
    assert!(crate::core::build_slurm_submit_request(&empty_cmd, None).is_err());
}

#[test]
fn slurm_cancel_request_and_rbac_permissions() {
    let (subpath, cancel_req) =
        crate::core::build_slurm_cancel_request("job-4821_ok", Some("operator stop"))
            .unwrap_or_else(|_| unreachable!());
    assert_eq!(subpath, "/slurm/jobs/job-4821_ok/cancel");
    assert_eq!(cancel_req.reason.as_deref(), Some("operator stop"));
    assert!(crate::core::build_slurm_cancel_request("../escape", None).is_err());
    assert!(crate::core::build_slurm_cancel_request("bad!id", None).is_err());

    let ro = crate::core::CallerPermissions {
        can_mutate_work: false,
        can_write_cairn: false,
        can_manage_projects: false,
        can_control_panes: false,
        is_admin: false,
    };
    assert!(!crate::core::slurm_mutation_allowed(ro));
    let writer = crate::core::CallerPermissions {
        can_mutate_work: true,
        ..ro
    };
    assert!(crate::core::slurm_mutation_allowed(writer));
    let admin = crate::core::CallerPermissions {
        is_admin: true,
        ..ro
    };
    assert!(crate::core::slurm_mutation_allowed(admin));
}
