//! Snapshot connectivity, machine degradation, Slurm readiness, Cairn structural gates, and slug helpers.

/// Returns `true` when the snapshot represents a live, reachable fleet connection.
#[must_use]
pub fn snapshot_is_connected(snapshot: &super::relay::CockpitSnapshot) -> bool {
    snapshot.error.is_none()
        && !matches!(
            snapshot.dispatch_state.trim().to_ascii_lowercase().as_str(),
            "" | "connecting" | "unreachable"
        )
}

/// Returns `true` when a machine is degraded (via `drift_state` or active `Degraded` condition).
#[must_use]
pub fn machine_is_degraded(machine: &crate::core::MachineRow) -> bool {
    machine
        .drift_state
        .as_deref()
        .is_some_and(|d| d.trim().eq_ignore_ascii_case("degraded"))
        || machine.conditions.iter().any(|c| {
            c.kind.trim().eq_ignore_ascii_case("degraded")
                && c.status.trim().eq_ignore_ascii_case("true")
        })
}

/// Collect currently unavailable (paused, draining, or non-available health) machine names.
#[must_use]
pub fn unavailable_machine_names(
    machines: &[crate::core::MachineRow],
) -> std::collections::BTreeSet<String> {
    machines
        .iter()
        .filter(|m| {
            m.pause_reason.is_some()
                || m.draining
                || !m.health.trim().eq_ignore_ascii_case("available")
        })
        .map(|m| m.name.clone())
        .collect()
}

/// Derive a [`kiln_fleet_core::action_witnesses::SlurmReadiness`] snapshot from optional coordinator `GET /v1/slurm/status`.
#[must_use]
pub fn slurm_readiness_from_status(
    status: Option<&kiln_fleet_core::wire_types::SlurmClusterStatusDto>,
) -> Option<kiln_fleet_core::action_witnesses::SlurmReadiness> {
    let s = status?;
    let allowed_partitions = if !s.allowed_partitions.is_empty() {
        s.allowed_partitions.clone()
    } else if !s.partitions.is_empty() {
        s.partitions
            .iter()
            .filter(|part| {
                let st = part.state.trim().to_ascii_lowercase();
                !st.contains("down") && !st.contains("inact")
            })
            .map(|part| part.name.clone())
            .collect()
    } else {
        Vec::new()
    };
    Some(kiln_fleet_core::action_witnesses::SlurmReadiness {
        configured: s.configured,
        enabled: s.enabled,
        active_jobs: s.active_jobs,
        max_in_flight: s.max_in_flight,
        default_partition: s.default_partition.clone().unwrap_or_default(),
        allowed_partitions,
        max_cpus: 0,
        max_gpus: 0,
        max_memory_mb: 0,
        max_time_limit_minutes: 0,
    })
}

/// Project `CairnChangeSummaryView` rows into `kiln-fleet-core` [`kiln_fleet_core::cairn_dag::CairnLaunchCandidate`]s.
#[must_use]
pub fn cairn_launch_candidates(
    changes: &[super::nexus::CairnChangeSummaryView],
) -> Vec<kiln_fleet_core::cairn_dag::CairnLaunchCandidate<'_>> {
    changes
        .iter()
        .map(|c| kiln_fleet_core::cairn_dag::CairnLaunchCandidate {
            repository: c.repository.as_str(),
            change_id: c.change_id.as_str(),
            archived: c.archived || c.stage.eq_ignore_ascii_case("archived"),
            task_done: c.task_done,
            task_total: c.task_total,
            depends_on: c.depends_on.as_slice(),
        })
        .collect()
}

/// Build the active (non-archived) dependency graph for `repository`.
#[must_use]
pub fn cairn_active_graph(
    changes: &[super::nexus::CairnChangeSummaryView],
    repository: &str,
) -> std::collections::BTreeMap<String, Vec<String>> {
    let repo = repository.trim();
    changes
        .iter()
        .filter(|c| {
            !c.archived
                && !c.stage.eq_ignore_ascii_case("archived")
                && c.repository.trim().eq_ignore_ascii_case(repo)
        })
        .map(|c| (c.change_id.clone(), c.depends_on.clone()))
        .collect()
}

/// Returns `true` when an enrolled project for `repository` has a non-empty local checkout path.
#[must_use]
pub fn project_has_checkout(
    projects: &[super::nexus::ProjectRecordView],
    repository: &str,
) -> bool {
    let repo = repository.trim();
    projects.iter().any(|p| {
        p.repository.trim().eq_ignore_ascii_case(repo)
            && p.checkout.as_deref().is_some_and(|c| !c.trim().is_empty())
    })
}

/// Returns `true` when `repository` is enrolled, enabled, and in `dispatchable` mode.
#[must_use]
pub fn project_is_dispatchable(
    projects: &[super::nexus::ProjectRecordView],
    repository: &str,
) -> bool {
    let repo = repository.trim();
    projects.iter().any(|p| {
        p.repository.trim().eq_ignore_ascii_case(repo)
            && p.enabled
            && p.mode.trim().eq_ignore_ascii_case("dispatchable")
    })
}

/// Check structural Cairn promotion gates on a summary row (proposal, design, tasks,
/// non-empty task checklist, `ready` stage, no missing active deps, no cycles).
#[must_use]
pub fn cairn_structural_gates_pass(
    change: &super::nexus::CairnChangeSummaryView,
    all_changes: &[super::nexus::CairnChangeSummaryView],
) -> bool {
    if change.archived
        || change.stage.eq_ignore_ascii_case("archived")
        || !change.stage.eq_ignore_ascii_case("ready")
        || !change.has_proposal
        || !change.has_design
        || !change.has_tasks
        || change.task_total == 0
    {
        return false;
    }
    let graph = cairn_active_graph(all_changes, &change.repository);
    if change
        .depends_on
        .iter()
        .any(|dep| !graph.contains_key(dep.as_str()))
    {
        return false;
    }
    !matches!(
        crate::core::evaluate_cairn_dag_launchability(
            all_changes,
            &change.repository,
            Some(&change.change_id),
        ),
        kiln_fleet_core::cairn_dag::CairnDagLaunchability::DependencyCycle
    )
}

/// Check structural Cairn promotion gates on a loaded inspector detail view.
#[must_use]
pub fn cairn_detail_structural_gates_pass(
    detail: &super::nexus::CairnChangeDetailView,
    validation: Option<&super::nexus::CairnValidationResultView>,
    all_changes: &[super::nexus::CairnChangeSummaryView],
) -> bool {
    if detail.archived || detail.stage.eq_ignore_ascii_case("archived") {
        return false;
    }
    if let Some(val) =
        validation.filter(|v| v.repository == detail.repository && v.change_id == detail.change_id)
        && !val.passed
    {
        return false;
    }
    if !detail.stage.eq_ignore_ascii_case("ready")
        || detail.proposal.trim().is_empty()
        || detail.design.trim().is_empty()
        || detail.tasks.trim().is_empty()
        || detail.task_items.is_empty()
    {
        return false;
    }
    let mut graph = cairn_active_graph(all_changes, &detail.repository);
    graph.insert(detail.change_id.clone(), detail.depends_on.clone());
    if detail
        .depends_on
        .iter()
        .any(|dep| !graph.contains_key(dep.as_str()))
    {
        return false;
    }
    !matches!(
        crate::core::evaluate_cairn_dag_launchability(
            all_changes,
            &detail.repository,
            Some(&detail.change_id),
        ),
        kiln_fleet_core::cairn_dag::CairnDagLaunchability::DependencyCycle
    )
}

/// Resolve the effective lifecycle state string for an [`crate::core::AttemptRow`], preferring
/// ended or `handoff_received` signals from either `state` or `phase`.
#[must_use]
pub fn attempt_effective_state(attempt: &crate::core::AttemptRow) -> &str {
    let state = attempt.state.trim();
    let phase = attempt.phase.trim();
    let is_terminal = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "succeeded"
                | "failed"
                | "cancelled"
                | "canceled"
                | "ended"
                | "terminal"
                | "expired"
                | "abandoned"
        )
    };
    if is_terminal(state) {
        return state;
    }
    if is_terminal(phase) {
        return phase;
    }
    if state.eq_ignore_ascii_case("handoff_received") {
        return state;
    }
    if phase.eq_ignore_ascii_case("handoff_received") {
        return phase;
    }
    if !state.is_empty() { state } else { phase }
}

/// Map a canonical [`kiln_fleet_core::finalizers::FinalizerKey`] to its snake_case
/// HTTP wire key (`worktree_pruned`, `claim_released`, etc.).
#[must_use]
pub const fn finalizer_key_wire_str(
    key: kiln_fleet_core::finalizers::FinalizerKey,
) -> &'static str {
    match key {
        kiln_fleet_core::finalizers::FinalizerKey::WorktreePruned => "worktree_pruned",
        kiln_fleet_core::finalizers::FinalizerKey::ClaimReleased => "claim_released",
        kiln_fleet_core::finalizers::FinalizerKey::HerdrPaneClosed => "herdr_pane_closed",
        kiln_fleet_core::finalizers::FinalizerKey::GuestStopped => "guest_stopped",
        kiln_fleet_core::finalizers::FinalizerKey::ArtifactFlushed => "artifact_flushed",
    }
}

/// Derive a safe `hc` connection ID slug from a user-provided label.
#[must_use]
pub fn derive_hc_connection_id_from_label(label: &str) -> String {
    let trimmed = label.trim();
    if trimmed.eq_ignore_ascii_case(crate::core::HC_ALL_CONNECTION_ID) {
        return crate::core::HC_ALL_CONNECTION_ID.to_owned();
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut was_prev_dash = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.') {
            out.push(ch.to_ascii_lowercase());
            was_prev_dash = false;
        } else if (ch == '-' || ch.is_whitespace()) && !out.is_empty() && !was_prev_dash {
            out.push('-');
            was_prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}
