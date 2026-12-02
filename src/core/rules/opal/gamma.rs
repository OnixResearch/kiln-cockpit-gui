//! Slurm batch-submit validation, partition/phase tone classifiers, and duration formatters.

struct ParsedSlurmResources {
    cpus: u32,
    memory_mb: u64,
    gpus: u32,
    time_limit_minutes: u32,
}

fn validate_slurm_partition(raw: &str) -> Result<String, String> {
    let partition = raw.trim();
    if partition.is_empty() || partition.len() > crate::core::MAX_SLURM_PARTITION_BYTES {
        return Err("Slurm partition must be 1..=64 characters.".to_owned());
    }
    if !partition
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!(
            "Slurm partition '{partition}' contains invalid characters."
        ));
    }
    Ok(partition.to_owned())
}

fn parse_slurm_resources(
    form: &crate::core::SlurmSubmitForm,
) -> Result<ParsedSlurmResources, String> {
    let cpus: u32 = form
        .cpus
        .trim()
        .parse()
        .map_err(|_| "CPUs must be a positive integer.".to_owned())?;
    if cpus == 0 {
        return Err("CPUs must be at least 1.".to_owned());
    }
    let memory_mb: u64 = form
        .mem_mb
        .trim()
        .parse()
        .map_err(|_| "Memory (MiB) must be a positive integer.".to_owned())?;
    if memory_mb < crate::core::MIN_SLURM_MEM_MB {
        return Err(format!(
            "Memory must be at least {} MiB.",
            crate::core::MIN_SLURM_MEM_MB
        ));
    }
    let gpus_raw = form.gpus.trim();
    let gpus: u32 = if gpus_raw.is_empty() {
        0
    } else {
        gpus_raw
            .parse()
            .map_err(|_| "GPUs must be a non-negative integer.".to_owned())?
    };
    let time_limit_minutes: u32 = form
        .time_min
        .trim()
        .parse()
        .map_err(|_| "Time limit (minutes) must be a positive integer.".to_owned())?;
    if time_limit_minutes == 0 {
        return Err("Time limit must be at least 1 minute.".to_owned());
    }
    Ok(ParsedSlurmResources {
        cpus,
        memory_mb,
        gpus,
        time_limit_minutes,
    })
}

fn parse_slurm_command(raw: &str) -> Result<Vec<String>, String> {
    if raw.bytes().any(|b| b.is_ascii_control()) {
        return Err("Command must not contain control characters.".to_owned());
    }
    let command: Vec<String> = raw.split_whitespace().map(ToOwned::to_owned).collect();
    if command.is_empty() {
        return Err("Batch job command is required.".to_owned());
    }
    if command.len() > crate::core::MAX_SLURM_COMMAND_ARGS {
        return Err(format!(
            "Batch job command exceeds {} arguments.",
            crate::core::MAX_SLURM_COMMAND_ARGS
        ));
    }
    if command
        .iter()
        .any(|arg| arg.len() > crate::core::MAX_SLURM_ARG_BYTES)
    {
        return Err(format!(
            "Batch job command argument exceeds {} bytes.",
            crate::core::MAX_SLURM_ARG_BYTES
        ));
    }
    Ok(command)
}

/// Validate the inline `SUBMIT BATCH JOB` form and build a `SlurmSubmitRequest`.
pub fn build_slurm_submit_request(
    form: &crate::core::SlurmSubmitForm,
    expected_rv: Option<u64>,
) -> Result<kiln_fleet_core::wire_types::SlurmSubmitRequest, String> {
    let partition = validate_slurm_partition(&form.partition)?;
    let resources = parse_slurm_resources(form)?;
    let command = parse_slurm_command(&form.command)?;
    Ok(kiln_fleet_core::wire_types::SlurmSubmitRequest {
        partition,
        cpus: resources.cpus,
        memory_mb: resources.memory_mb,
        gpus: resources.gpus,
        time_limit_minutes: resources.time_limit_minutes,
        command,
        work_id: None,
        tenant: None,
        job_label: None,
        expected_rv,
        depends_on_job_ids: Vec::new(),
        working_dir: None,
        repository: None,
        change_id: None,
    })
}

/// Map a Slurm partition state string (`up`, `drain`, `down`, …) to a semantic [`crate::core::SignalTone`].
#[must_use]
pub fn classify_slurm_partition_tone(state: &str) -> crate::core::SignalTone {
    let lower = state.trim().to_ascii_lowercase();
    if lower.starts_with("up") || lower == "idle" || lower == "mix" || lower == "mixed" {
        crate::core::SignalTone::Success
    } else if lower.contains("drain") || lower.starts_with("alloc") {
        crate::core::SignalTone::Warning
    } else if lower.contains("down") || lower.contains("inact") {
        crate::core::SignalTone::Danger
    } else {
        crate::core::SignalTone::Info
    }
}

/// Map a Slurm job phase string to a semantic [`crate::core::SignalTone`].
#[must_use]
pub fn classify_slurm_phase_tone(phase: &str) -> crate::core::SignalTone {
    let lower = phase.trim().to_ascii_lowercase();
    match lower.as_str() {
        "running" | "completed" | "succeeded" | "active" => crate::core::SignalTone::Success,
        "pending" | "queued" | "configuring" => crate::core::SignalTone::Queued,
        "completing" | "suspended" | "preempted" | "cancelling" => crate::core::SignalTone::Warning,
        "failed" | "cancelled" | "canceled" | "timeout" | "node_fail" | "out_of_memory"
        | "boot_fail" => crate::core::SignalTone::Danger,
        _ => crate::core::SignalTone::Info,
    }
}

/// Format a Slurm job's elapsed runtime and wall-clock time limit (e.g. `12m05s / 60m`).
#[must_use]
pub fn format_slurm_elapsed_limit(elapsed_secs: Option<u64>, limit_minutes: Option<u32>) -> String {
    let elapsed = match elapsed_secs {
        Some(secs) if secs >= 3_600 => {
            let h = secs / 3_600;
            let m = (secs % 3_600) / 60;
            format!("{h}h{m:02}m")
        }
        Some(secs) if secs >= 60 => {
            let m = secs / 60;
            let s = secs % 60;
            format!("{m}m{s:02}s")
        }
        Some(secs) => format!("{secs}s"),
        None => "-".to_owned(),
    };
    let limit = match limit_minutes {
        Some(mins) if mins >= 60 && mins.is_multiple_of(60) => format!("{}h", mins / 60),
        Some(mins) if mins >= 60 => format!("{}h{:02}m", mins / 60, mins % 60),
        Some(mins) => format!("{mins}m"),
        None => "inf".to_owned(),
    };
    format!("{elapsed} / {limit}")
}

/// Format a Slurm partition's optional max wall-clock time limit (`max_time_minutes`).
#[must_use]
pub fn format_slurm_max_time(max_time_minutes: Option<u32>) -> String {
    match max_time_minutes {
        Some(mins) if mins >= 1_440 && mins.is_multiple_of(1_440) => {
            format!("{}d", mins / 1_440)
        }
        Some(mins) if mins >= 60 && mins.is_multiple_of(60) => format!("{}h", mins / 60),
        Some(mins) if mins >= 60 => format!("{}h{:02}m", mins / 60, mins % 60),
        Some(mins) => format!("{mins}m"),
        None => "UNLIMITED".to_owned(),
    }
}

/// RBAC gate for Slurm job submission and cancellation (`can_mutate_work || is_admin`).
#[cfg(test)]
#[must_use]
pub const fn slurm_mutation_allowed(perms: crate::core::CallerPermissions) -> bool {
    perms.can_mutate_work || perms.is_admin
}
