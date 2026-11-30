//! Pure functional core for `kiln-cockpit-gui`.
//!
//! Zero I/O, zero `iced` coupling. Delegates snapshot parsing, filter predicates,
//! freshness constants, and Rex OSC 7501 parsing to `kiln-ui-core` while owning
//! desktop-specific 60 FPS gauge interpolation and offline Egglog verification.

use std::collections::BTreeMap;

use kiln_ui_core::fleet_snapshot;
use kiln_ui_core::terminal_protocol::{ProgramStatusStore, extract_osc7501_sequences};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use kiln_ui_core::DEFAULT_NUDGE_TEMPLATE;
pub use kiln_ui_core::fleet_snapshot::{
    ClaimSnapshot as ClaimRow, CockpitSection as CockpitTab, FinalizerSnapshot as FinalizerRow,
    PaneSnapshot as PaneRow, WatchBatch, WorkSnapshot as WorkRow, parse_watch_json,
};
/// Kiln's authoritative 30-second snapshot freshness window for state mutations.
pub use kiln_ui_core::safety::CONTROL_FRESHNESS_MS;

/// Lease extension duration used by Claim Renew actions.
pub const CLAIM_RENEW_MINUTES: u64 = 30;
/// Hard upper bound on `max_slots` for any single machine live policy override.
pub const MAX_MACHINE_SLOT_CAP: u32 = 128;
/// Default compute pool identifier used by cockpit autoscaling actions.
pub const DEFAULT_AUTOSCALE_POOL_ID: &str = "nix-builders";
/// Default compute provisioner provider used by cockpit autoscaling actions.
pub const DEFAULT_AUTOSCALE_PROVIDER: &str = "micro_vm_pool";
/// Default minimum worker floor for cockpit compute autoscaling.
pub const DEFAULT_AUTOSCALE_MIN_WORKERS: u32 = 1;
/// Default maximum worker ceiling for cockpit compute autoscaling.
pub const DEFAULT_AUTOSCALE_MAX_WORKERS: u32 = 8;
/// Default target queued items per worker for cockpit compute autoscaling.
pub const DEFAULT_AUTOSCALE_TARGET_QUEUE_PER_WORKER: u32 = 2;
/// Default scale-up cooldown window in milliseconds.
pub const DEFAULT_AUTOSCALE_UP_COOLDOWN_MS: u64 = 30_000;
/// Default scale-down cooldown window in milliseconds.
pub const DEFAULT_AUTOSCALE_DOWN_COOLDOWN_MS: u64 = 60_000;
/// Default maximum workers added or removed in a single scaling step.
pub const DEFAULT_AUTOSCALE_MAX_STEP: u32 = 4;
/// Default estimated worker unit cost in US cents per hour.
pub const DEFAULT_AUTOSCALE_UNIT_COST_CENTS_HR: u64 = 100;
/// Default hourly budget ceiling in US cents.
pub const DEFAULT_AUTOSCALE_MAX_BUDGET_CENTS_HR: u64 = 2_000;
/// Default fallback pressure reading in permille when hosts have no CPU samples.
pub const DEFAULT_AUTOSCALE_PRESSURE_PERMILLE: u16 = 500;
/// Default local loopback `kiln-fleet` endpoint.
pub const DEFAULT_LOCAL_URL: &str = "http://127.0.0.1:8095";
/// Default tailnet/production Kiln Factory console endpoint.
pub const DEFAULT_REMOTE_URL: &str = "https://kiln.blr.dev";

/// Sample Egglog workflow-equivalence request pre-loaded into the Verifier tab.
pub const SAMPLE_EGGLOG_WORKFLOW: &str = r#"{
  "mode": "workflow_equivalence",
  "old": {
    "nodes": {
      "gate": { "kind": "test", "depends_on": ["fmt", "lint"] }
    }
  },
  "new": {
    "nodes": {
      "gate": { "depends_on": ["lint", "fmt", "fmt"], "kind": "test" }
    }
  }
}"#;

/// Sample Egglog 4-version `(O, A, B, M)` semantic-merge request.
pub const SAMPLE_EGGLOG_MERGE: &str = r#"{
  "mode": "semantic_merge",
  "base": { "a": 1, "b": 2 },
  "variant_a": { "a": 10, "b": 2 },
  "variant_b": { "a": 1, "b": 20 },
  "candidate": { "a": 10, "b": 20 }
}"#;

/// Ordered cockpit tabs paired with their desktop UI labels.
pub const COCKPIT_TABS: [(CockpitTab, &str); 5] = [
    (CockpitTab::Machines, "Machines"),
    (CockpitTab::Claims, "Claims"),
    (CockpitTab::Work, "Work Queue"),
    (CockpitTab::Panes, "Live Panes"),
    (CockpitTab::Egglog, "Egglog Verifier"),
];

/// Return the display label for a [`CockpitTab`].
#[must_use]
pub fn tab_label(tab: CockpitTab) -> &'static str {
    COCKPIT_TABS
        .iter()
        .find(|(candidate, _)| *candidate == tab)
        .map_or(tab.as_str(), |(_, label)| *label)
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct MachineRow {
    pub name: String,
    pub health: String,
    pub draining: bool,
    pub cpu_pct: Option<u64>,
    pub mem_pct: Option<u64>,
    pub gpu_pct: Option<u64>,
    pub overloaded: bool,
    pub free_slots: u64,
    pub cap_slots: u64,
    pub drift_state: Option<String>,
    pub cordon_reason: Option<String>,
    pub taint_count: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct AttemptRow {
    pub attempt_id: String,
    pub repository: String,
    pub phase: String,
    pub machine: String,
    pub agent_name: String,
    pub kind: String,
    pub fence: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReconcilePlanSummary {
    pub dry_run: bool,
    pub drift_action_count: usize,
    pub halted: bool,
    pub halt_reason: Option<String>,
    pub finalizer_action_count: usize,
    pub terminating_attempts: usize,
    pub stuck_attempts: usize,
    pub in_sync_count: usize,
    pub drifted_count: usize,
    pub degraded_count: usize,
}

/// Redacted API token metadata view (never stores plaintext secrets or digests).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ApiTokenView {
    pub token_id: String,
    pub label: String,
    pub owner: String,
    pub role: String,
    #[serde(default)]
    pub allowed_repos: Vec<String>,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub expires_ms: u64,
    #[serde(default)]
    pub revoked_at_ms: Option<u64>,
}

/// Candidate-bound contributor pull-request approval view.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct PrApprovalView {
    pub approval_id: String,
    pub repository: String,
    #[serde(default)]
    pub pull_request_number: u64,
    pub candidate_id: String,
    pub revision: String,
    pub author: String,
    pub status: String,
    #[serde(default)]
    pub decided_by: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Public OIDC Workload Identity discovery + JWKS summary view.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorkloadIdentityView {
    pub issuer: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub key_count: usize,
    #[serde(default)]
    pub active_kid: Option<String>,
}

/// Dry-run self-healing CI remediation plan preview.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RemediationPreview {
    pub fingerprint: String,
    pub action: String,
    pub reason: String,
}

/// Live hot-reloaded fleet policy state returned by `POST /v1/config/reload`.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct LivePolicyView {
    pub generation: u64,
    pub autonomous_reconcile: bool,
    pub auto_remediate: bool,
    #[serde(default)]
    pub machine_slot_overrides: BTreeMap<String, u32>,
}

/// Deterministic compute pool autoscaling decision (`POST /v1/compute/scale/{plan,apply}`).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct AutoscaleDecisionView {
    pub pool_id: String,
    pub action: String,
    pub delta: u32,
    pub current_workers: u32,
    pub target_workers: u32,
    pub reason: String,
}

/// Input parameters for building a `POST /v1/compute/scale/{plan,apply}` payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ComputeScaleInput<'a> {
    pub pool_id: &'a str,
    pub provider: &'a str,
    pub min_workers: u32,
    pub max_workers: u32,
    pub queue_depth: u32,
    pub active_workers: u32,
    pub idle_workers: u32,
    pub pressure_permille: u16,
}

/// Build a validated JSON request body for `POST /v1/compute/scale/{plan,apply}`.
#[must_use]
pub fn build_compute_scale_payload(input: &ComputeScaleInput<'_>) -> Value {
    let clamped_min = input.min_workers.min(input.max_workers);
    let clamped_pressure = input.pressure_permille.min(1_000);
    serde_json::json!({
        "spec": {
            "pool_id": input.pool_id,
            "provider": input.provider,
            "min_workers": clamped_min,
            "max_workers": input.max_workers,
            "target_queue_per_worker": DEFAULT_AUTOSCALE_TARGET_QUEUE_PER_WORKER,
            "scale_up_cooldown_ms": DEFAULT_AUTOSCALE_UP_COOLDOWN_MS,
            "scale_down_cooldown_ms": DEFAULT_AUTOSCALE_DOWN_COOLDOWN_MS,
            "max_scale_step": DEFAULT_AUTOSCALE_MAX_STEP,
            "unit_cost_cents_per_hour": DEFAULT_AUTOSCALE_UNIT_COST_CENTS_HR,
            "max_hourly_budget_cents": DEFAULT_AUTOSCALE_MAX_BUDGET_CENTS_HR,
        },
        "observation": {
            "queue_depth": input.queue_depth,
            "active_workers": input.active_workers,
            "idle_workers": input.idle_workers,
            "pressure_permille": clamped_pressure,
        }
    })
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CockpitSnapshot {
    pub machines: Vec<MachineRow>,
    pub claims: Vec<ClaimRow>,
    pub work: Vec<WorkRow>,
    pub attempts: Vec<AttemptRow>,
    pub panes: Vec<PaneRow>,
    pub dispatch_state: String,
    pub error: Option<String>,
    pub observed_at_ms: u64,
    pub head_rv: u64,
    pub finalizers: Vec<FinalizerRow>,
    pub reconcile_plan: Option<ReconcilePlanSummary>,
    #[serde(default)]
    pub tokens: Vec<ApiTokenView>,
    #[serde(default)]
    pub approvals: Vec<PrApprovalView>,
    #[serde(default)]
    pub workload_identity: Option<WorkloadIdentityView>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PendingMutation {
    DrainMachine {
        machine: String,
        draining: bool,
    },
    CordonMachine {
        machine: String,
        cordon: bool,
        reason: String,
    },
    DispatchPause {
        pause: bool,
    },
    RenewClaim {
        identity: String,
        fence: u64,
        scope: String,
    },
    ReleaseClaim {
        identity: String,
        fence: u64,
        scope: String,
    },
    PromptAttempt {
        attempt_id: String,
        agent_name: String,
        message: String,
    },
    InterruptAttempt {
        attempt_id: String,
        agent_name: String,
    },
    RevokeToken {
        token_id: String,
    },
    DecidePrApproval {
        approval_id: String,
        expected_candidate_id: String,
        approve: bool,
        reason: Option<String>,
    },
    ReloadConfig {
        machine_slot: Option<(String, u32)>,
        autonomous_reconcile: Option<bool>,
        auto_remediate: Option<bool>,
        reload_from_disk: bool,
    },
    ApplyRemediation {
        repository: String,
        branch: String,
        revision: String,
        candidate_id: String,
        gate_name: String,
        error_summary: String,
    },
    ApplyComputeScale {
        pool_id: String,
        provider: String,
        min_workers: u32,
        max_workers: u32,
        queue_depth: u32,
        active_workers: u32,
        idle_workers: u32,
    },
}

impl PendingMutation {
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::DrainMachine { machine, draining } => {
                if *draining {
                    format!("DRAIN host '{machine}' (stops new dispatches to it)?")
                } else {
                    format!("UNDRAIN host '{machine}' (re-admits dispatches)?")
                }
            }
            Self::CordonMachine {
                machine, cordon, ..
            } => {
                if *cordon {
                    format!("CORDON host '{machine}' (blocks new scheduling; checks FDB quorum)?")
                } else {
                    format!("UNCORDON host '{machine}' (re-admits scheduling if not degraded)?")
                }
            }
            Self::DispatchPause { pause } => {
                if *pause {
                    "PAUSE global fleet dispatch?".to_owned()
                } else {
                    "RESUME global fleet dispatch?".to_owned()
                }
            }
            Self::RenewClaim { scope, fence, .. } => {
                format!("RENEW claim '{scope}' (fence {fence}) by +{CLAIM_RENEW_MINUTES}m?")
            }
            Self::ReleaseClaim { scope, fence, .. } => {
                format!("RELEASE claim '{scope}' (fence {fence}) immediately?")
            }
            Self::PromptAttempt {
                agent_name,
                message,
                ..
            } => {
                let preview: String = message.chars().take(60).collect();
                format!("SEND PROMPT to '{agent_name}': \"{preview}\"?")
            }
            Self::InterruptAttempt { agent_name, .. } => {
                format!("INTERRUPT active agent '{agent_name}' (sends Ctrl-C)?")
            }
            Self::RevokeToken { token_id } => {
                format!("REVOKE API token '{token_id}' permanently?")
            }
            Self::DecidePrApproval {
                approval_id,
                expected_candidate_id,
                approve,
                ..
            } => {
                if *approve {
                    format!(
                        "APPROVE PR gate '{approval_id}' (candidate '{expected_candidate_id}')?"
                    )
                } else {
                    format!("REJECT PR gate '{approval_id}' (candidate '{expected_candidate_id}')?")
                }
            }
            Self::ReloadConfig {
                machine_slot,
                autonomous_reconcile,
                auto_remediate,
                reload_from_disk,
            } => {
                let mut parts = Vec::new();
                if *reload_from_disk {
                    parts.push("reload from disk".to_owned());
                }
                if let Some((machine, max_slots)) = machine_slot {
                    parts.push(format!("machine '{machine}' max_slots={max_slots}"));
                }
                if let Some(enabled) = autonomous_reconcile {
                    parts.push(format!("autonomous_reconcile={enabled}"));
                }
                if let Some(enabled) = auto_remediate {
                    parts.push(format!("auto_remediate={enabled}"));
                }
                if parts.is_empty() {
                    "RELOAD live fleet config (no-op patch)?".to_owned()
                } else {
                    format!("RELOAD live fleet config ({})?", parts.join(", "))
                }
            }
            Self::ApplyRemediation {
                repository,
                branch,
                revision,
                candidate_id,
                gate_name,
                error_summary,
            } => {
                let rev_short: String = revision.chars().take(12).collect();
                let err_preview: String = error_summary.chars().take(48).collect();
                format!(
                    "APPLY REMEDIATION for '{repository}'@{branch} ({rev_short}, candidate '{candidate_id}', gate '{gate_name}'): \"{err_preview}\"?"
                )
            }
            Self::ApplyComputeScale {
                pool_id,
                provider,
                min_workers,
                max_workers,
                queue_depth,
                active_workers,
                idle_workers,
            } => format!(
                "APPLY COMPUTE SCALE on pool '{pool_id}' ({provider}, bounds {min_workers}..={max_workers}, queue={queue_depth}, active={active_workers}, idle={idle_workers})?"
            ),
        }
    }
}

/// Target frame interval for 60 FPS demand-driven gauge interpolation (`16.67 ms`).
pub const TARGET_FRAME_SECS: f32 = 1.0 / 60.0;
/// Convergence threshold (in percentage points) below which 60 FPS animation
/// snaps to target and yields back to 0% idle CPU.
pub const GAUGE_SETTLE_EPSILON: f32 = 0.15;

/// Pure 60 FPS exponential-ease gauge interpolator for smooth host telemetry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GaugeAnimator {
    current: BTreeMap<String, f32>,
    target: BTreeMap<String, f32>,
}

impl GaugeAnimator {
    /// Update target percentages from the latest observed machine rows.
    pub fn set_targets(&mut self, machines: &[MachineRow]) {
        for m in machines {
            if let Some(cpu) = m.cpu_pct {
                self.set_metric(&format!("{}:cpu", m.name), cpu as f32);
            }
            if let Some(mem) = m.mem_pct {
                self.set_metric(&format!("{}:mem", m.name), mem as f32);
            }
            if let Some(gpu) = m.gpu_pct {
                self.set_metric(&format!("{}:gpu", m.name), gpu as f32);
            }
        }
    }

    fn set_metric(&mut self, key: &str, value: f32) {
        let clamped = value.clamp(0.0, 100.0);
        self.target.insert(key.to_owned(), clamped);
        self.current.entry(key.to_owned()).or_insert(clamped);
    }

    /// Return the smoothed display percentage for `(machine, metric)`.
    #[must_use]
    pub fn display(&self, machine: &str, metric: &str, fallback: u64) -> f32 {
        self.current
            .get(&format!("{machine}:{metric}"))
            .copied()
            .unwrap_or(fallback as f32)
    }

    /// Returns `true` only while at least one gauge is actively easing toward
    /// its target (so the 60 FPS frame subscription turns off completely at rest).
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.target.iter().any(|(k, tgt)| {
            let cur = self.current.get(k).copied().unwrap_or(*tgt);
            (tgt - cur).abs() > GAUGE_SETTLE_EPSILON
        })
    }

    /// Advance all active gauges by `dt_secs` (clamped to `[1ms, 50ms]`).
    pub fn step(&mut self, dt_secs: f32) {
        let dt = dt_secs.clamp(0.001, 0.05);
        // Smooth critically damped-feel exponential ease (~180ms settle at 60fps).
        let alpha = 1.0 - (-14.0 * dt).exp();
        for (k, tgt) in &self.target {
            let cur = self.current.get(k).copied().unwrap_or(*tgt);
            let diff = tgt - cur;
            let next = if diff.abs() <= GAUGE_SETTLE_EPSILON {
                *tgt
            } else {
                cur + diff * alpha
            };
            self.current.insert(k.clone(), next);
        }
    }
}

/// Fail-closed snapshot freshness check (`<= 30_000 ms`).
pub fn check_freshness(observed_at_ms: u64, now_ms: u64) -> Result<u64, String> {
    if observed_at_ms == 0 {
        return Err("BLOCKED: no live snapshot observed yet; click Refresh first.".to_owned());
    }
    let age_ms = now_ms.saturating_sub(observed_at_ms);
    if age_ms > CONTROL_FRESHNESS_MS {
        return Err(format!(
            "BLOCKED (safety ladder): snapshot is stale ({}s > {}s); click Refresh before mutating.",
            age_ms / 1_000,
            CONTROL_FRESHNESS_MS / 1_000
        ));
    }
    Ok(age_ms)
}

/// Validate and trim an optional Bearer token from `KILN_FLEET_TOKEN`.
/// Rejects empty values, CR/LF, ASCII control characters, or internal whitespace.
#[must_use]
pub fn sanitize_bearer_token(raw: &str) -> Option<String> {
    if raw.chars().any(|ch| ch == '\r' || ch == '\n') {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Determine whether a base URL speaks direct `kiln-fleet` `/v1` or `kiln-web-service` `/api/fleet`.
#[must_use]
pub fn api_prefix(base_url: &str) -> &'static str {
    if base_url.contains("127.0.0.1") || base_url.contains("localhost") {
        "/v1"
    } else {
        "/api/fleet"
    }
}

#[must_use]
pub fn matches_filter(filter: &str, haystack: &str) -> bool {
    fleet_snapshot::matches_filter(haystack, filter.trim())
}

fn extract_slot_totals(value: &Value) -> Vec<(u64, u64)> {
    value
        .get("machines")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter(|m| m.is_object())
                .map(|m| {
                    m.get("slots")
                        .and_then(Value::as_object)
                        .map(|slots| {
                            slots.values().fold((0u64, 0u64), |(f, c), entry| {
                                let ef = entry.get("free").and_then(Value::as_u64).unwrap_or(0);
                                let ec = entry.get("capacity").and_then(Value::as_u64).unwrap_or(0);
                                (f.saturating_add(ef), c.saturating_add(ec))
                            })
                        })
                        .unwrap_or((0, 0))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn machine_rows_from_snapshots(
    snapshots: Vec<fleet_snapshot::MachineSnapshot>,
    slot_rows: &[(u64, u64)],
) -> Vec<MachineRow> {
    snapshots
        .into_iter()
        .enumerate()
        .map(|(idx, s)| {
            let (free_slots, cap_slots) = slot_rows.get(idx).copied().unwrap_or((0, 0));
            MachineRow {
                name: s.name,
                health: s.health,
                draining: s.draining,
                cpu_pct: s.cpu_pct,
                mem_pct: s.mem_pct,
                gpu_pct: s.gpu_pct,
                overloaded: s.overloaded,
                free_slots,
                cap_slots,
                drift_state: s.drift_state,
                cordon_reason: s.cordon_reason,
                taint_count: s.taint_count,
            }
        })
        .collect()
}

#[must_use]
pub fn parse_machines_json(value: &Value) -> Vec<MachineRow> {
    let snapshots = fleet_snapshot::parse_machines_json(&value.to_string());
    let slot_rows = extract_slot_totals(value);
    machine_rows_from_snapshots(snapshots, &slot_rows)
}

/// Parse a unified `/v1/snapshot` (or `/api/fleet/snapshot`) JSON response via
/// [`fleet_snapshot::parse_unified_snapshot_json`] and enrich slots, attempts,
/// scheduling fallback fields, and dispatch state.
#[must_use]
pub fn parse_snapshot_json(raw: &str, observed_at_ms: u64) -> Option<CockpitSnapshot> {
    let base = fleet_snapshot::parse_unified_snapshot_json(raw, observed_at_ms)?;
    let value: Value = serde_json::from_str(raw).ok()?;
    let slot_rows = value
        .get("machines")
        .map(extract_slot_totals)
        .unwrap_or_default();
    let mut machines = machine_rows_from_snapshots(base.machines, &slot_rows);

    if let Some(scheduling) = value.get("scheduling") {
        let cordons = scheduling.get("cordons").and_then(Value::as_object);
        let taints = scheduling.get("taints").and_then(Value::as_object);
        for m in &mut machines {
            if m.cordon_reason.is_none()
                && let Some(reason) = cordons
                    .and_then(|map| map.get(&m.name))
                    .and_then(|c| c.get("Cordoned"))
                    .and_then(|c| c.get("reason"))
                    .and_then(Value::as_str)
            {
                m.cordon_reason = Some(reason.to_owned());
            }
            if m.taint_count == 0
                && let Some(count) = taints
                    .and_then(|map| map.get(&m.name))
                    .and_then(Value::as_array)
                    .map(Vec::len)
            {
                m.taint_count = count;
            }
        }
    }

    let attempts = value
        .get("attempts")
        .map(parse_attempts_json)
        .unwrap_or_default();
    let tokens = value
        .get("tokens")
        .map(|raw_tokens| {
            if raw_tokens.is_array() {
                parse_tokens_json(&serde_json::json!({ "tokens": raw_tokens }))
            } else {
                parse_tokens_json(raw_tokens)
            }
        })
        .unwrap_or_default();
    let approvals = value
        .get("approvals")
        .map(|raw_approvals| {
            if raw_approvals.is_array() {
                parse_approvals_json(&serde_json::json!({ "approvals": raw_approvals }))
            } else {
                parse_approvals_json(raw_approvals)
            }
        })
        .unwrap_or_default();
    let dispatch_state = value
        .get("dispatch_state")
        .or_else(|| value.pointer("/dispatch/state"))
        .and_then(Value::as_str)
        .map_or(base.dispatch_state, ToOwned::to_owned);

    Some(CockpitSnapshot {
        machines,
        claims: base.claims,
        work: base.work,
        attempts,
        panes: base.panes,
        dispatch_state,
        error: base.error,
        observed_at_ms: base.observed_at_ms,
        head_rv: base.head_rv,
        finalizers: base.finalizers,
        reconcile_plan: None,
        tokens,
        approvals,
        workload_identity: None,
    })
}

/// Returns `true` when a `/v1/watch` batch indicates state changed or `410` resync is required.
#[must_use]
pub fn should_refetch_after_watch(current_rv: u64, batch: &WatchBatch) -> bool {
    batch.resync_required || batch.head_rv != current_rv || !batch.events.is_empty()
}

fn format_halt_reason(reason: &Value) -> String {
    if let Some(hosts) = reason
        .pointer("/degraded_hosts/hosts")
        .and_then(Value::as_array)
    {
        let joined = hosts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return format!("degraded hosts: {joined}");
    }
    if let Some(fdb) = reason.get("fdb_blocked") {
        let host = fdb.get("host").and_then(Value::as_str).unwrap_or("host");
        let budget = fdb
            .get("budget")
            .and_then(Value::as_str)
            .unwrap_or("budget");
        return format!("FDB blocked: {host} ({budget})");
    }
    if let Some(hosts) = reason
        .pointer("/concurrency_cap_reached/active_hosts")
        .and_then(Value::as_array)
    {
        let joined = hosts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return format!("concurrency cap: {joined}");
    }
    "rollout halted".to_owned()
}

/// Parse a read-only `GET /v1/reconcile/plan` (or `/api/fleet/reconcile/plan`) response.
#[must_use]
pub fn parse_reconcile_plan_json(value: &Value) -> Option<ReconcilePlanSummary> {
    if value.get("drift_plan").is_none()
        && value.get("finalizer_plan").is_none()
        && value.get("dry_run").is_none()
    {
        return None;
    }
    let dry_run = value
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let drift_plan = value.get("drift_plan");
    let drift_actions = drift_plan
        .and_then(|d| d.get("actions"))
        .and_then(Value::as_array);
    let drift_action_count = drift_actions.map_or(0, Vec::len);
    let halt_reason = drift_actions.and_then(|actions| {
        actions.iter().find_map(|action| {
            action.get("halt_rollout").map(|halt| {
                halt.get("reason")
                    .map_or_else(|| "rollout halted".to_owned(), format_halt_reason)
            })
        })
    });
    let halted = halt_reason.is_some();

    let count_hosts = |key: &str| -> usize {
        drift_plan
            .and_then(|d| d.get(key))
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    };

    let fin_plan = value.get("finalizer_plan");
    let finalizer_action_count = fin_plan
        .and_then(|f| f.get("actions"))
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let terminating_attempts = fin_plan
        .and_then(|f| f.get("terminating_attempts"))
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let stuck_attempts = fin_plan
        .and_then(|f| f.get("stuck_attempts"))
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);

    Some(ReconcilePlanSummary {
        dry_run,
        drift_action_count,
        halted,
        halt_reason,
        finalizer_action_count,
        terminating_attempts,
        stuck_attempts,
        in_sync_count: count_hosts("in_sync_hosts"),
        drifted_count: count_hosts("drifted_hosts"),
        degraded_count: count_hosts("degraded_hosts"),
    })
}

fn non_empty_clean_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    let text = value.get(key).and_then(Value::as_str)?.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

/// Parse redacted `GET /v1/tokens` (or `/api/fleet/tokens`) JSON payload.
/// Fails closed on malformed entries and never stores plaintext secrets or digests.
#[must_use]
pub fn parse_tokens_json(value: &Value) -> Vec<ApiTokenView> {
    let Some(rows) = value.get("tokens").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|item| {
            if !item.is_object() {
                return None;
            }
            let token_id = non_empty_clean_str(item, "token_id")?.to_owned();
            let owner = non_empty_clean_str(item, "owner")?.to_owned();
            let role = non_empty_clean_str(item, "role")?.to_owned();
            let label = item
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let allowed_repos = item
                .get("allowed_repos")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let created_ms = item.get("created_ms").and_then(Value::as_u64).unwrap_or(0);
            let expires_ms = item.get("expires_ms").and_then(Value::as_u64).unwrap_or(0);
            let revoked_at_ms = item.get("revoked_at_ms").and_then(Value::as_u64);
            Some(ApiTokenView {
                token_id,
                label,
                owner,
                role,
                allowed_repos,
                created_ms,
                expires_ms,
                revoked_at_ms,
            })
        })
        .collect()
}

/// Parse `GET /v1/approvals` (or `/api/fleet/approvals`) JSON payload.
/// Fails closed on entries missing required identity, candidate, or status fields.
#[must_use]
pub fn parse_approvals_json(value: &Value) -> Vec<PrApprovalView> {
    let Some(rows) = value.get("approvals").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|item| {
            if !item.is_object() {
                return None;
            }
            let approval_id = non_empty_clean_str(item, "approval_id")?.to_owned();
            let repository = non_empty_clean_str(item, "repository")?.to_owned();
            let pull_request_number = item.get("pull_request_number").and_then(Value::as_u64)?;
            let candidate_id = non_empty_clean_str(item, "candidate_id")?.to_owned();
            let status = non_empty_clean_str(item, "status")?.to_owned();
            let revision = item
                .get("revision")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let author = item
                .get("author")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.chars().any(char::is_control))
                .unwrap_or("")
                .to_owned();
            let decided_by = item
                .get("decided_by")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .map(ToOwned::to_owned);
            let reason = item
                .get("reason")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .map(ToOwned::to_owned);
            Some(PrApprovalView {
                approval_id,
                repository,
                pull_request_number,
                candidate_id,
                revision,
                author,
                status,
                decided_by,
                reason,
            })
        })
        .collect()
}

/// Parse `/.well-known/openid-configuration` + `/.well-known/jwks.json` into a
/// read-only [`WorkloadIdentityView`]. Fails closed on malformed discovery or JWKS.
#[must_use]
pub fn parse_workload_identity_json(
    discovery: &Value,
    jwks: &Value,
) -> Option<WorkloadIdentityView> {
    let issuer = non_empty_clean_str(discovery, "issuer")?;
    let jwks_uri = non_empty_clean_str(discovery, "jwks_uri")?;
    if (!issuer.starts_with("https://") && !issuer.starts_with("http://"))
        || (!jwks_uri.starts_with("https://") && !jwks_uri.starts_with("http://"))
    {
        return None;
    }
    let keys = jwks.get("keys").and_then(Value::as_array)?;
    if !keys.iter().all(Value::is_object) {
        return None;
    }
    let active_kid = keys
        .iter()
        .find_map(|key| non_empty_clean_str(key, "kid").map(ToOwned::to_owned));
    Some(WorkloadIdentityView {
        issuer: issuer.to_owned(),
        jwks_uri: jwks_uri.to_owned(),
        key_count: keys.len(),
        active_kid,
    })
}

/// Parse a read-only `POST /v1/remediate/plan` (or `/api/fleet/remediate/plan`) response.
/// Fails closed when `fingerprint` or a valid `decision.outcome` is missing.
#[must_use]
pub fn parse_remediation_plan_json(value: &Value) -> Option<RemediationPreview> {
    let fingerprint = non_empty_clean_str(value, "fingerprint")?.to_owned();
    let decision = value.get("decision")?;
    let outcome = non_empty_clean_str(decision, "outcome")?;
    let reason = match outcome {
        "disabled" => "automated remediation is disabled by policy".to_owned(),
        "branch_not_eligible" => {
            let branch = non_empty_clean_str(decision, "branch")?;
            format!("branch '{branch}' is not eligible for auto-remediation")
        }
        "skip_active_duplicate" => {
            let active_candidate = non_empty_clean_str(decision, "active_candidate_id")?;
            format!("active repair already running for candidate '{active_candidate}'")
        }
        "defer_cooldown" => {
            let retry_after_ms = decision.get("retry_after_ms").and_then(Value::as_u64)?;
            if retry_after_ms >= 1_000 {
                format!("cooldown active (retry after {}s)", retry_after_ms / 1_000)
            } else {
                format!("cooldown active (retry after {retry_after_ms}ms)")
            }
        }
        "enqueue_repair_work" => {
            let prompt_summary = non_empty_clean_str(decision, "prompt_summary")?;
            let attempt = decision.get("attempt_number").and_then(Value::as_u64);
            let priority = non_empty_clean_str(decision, "priority_label");
            match (attempt, priority) {
                (Some(n), Some(prio)) => format!("attempt #{n} ({prio}): {prompt_summary}"),
                (Some(n), None) => format!("attempt #{n}: {prompt_summary}"),
                _ => prompt_summary.to_owned(),
            }
        }
        "escalate_operator" => {
            let raw_reason = non_empty_clean_str(decision, "reason")?;
            match decision.get("attempts_exhausted").and_then(Value::as_u64) {
                Some(n) if n > 0 => format!("{raw_reason} (attempts exhausted: {n})"),
                _ => raw_reason.to_owned(),
            }
        }
        _ => return None,
    };
    Some(RemediationPreview {
        fingerprint,
        action: outcome.to_owned(),
        reason,
    })
}

fn opt_u32(value: &Value, key: &str) -> Option<u32> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

/// Parse a `POST /v1/config/reload` (or `/api/fleet/config/reload`) response or
/// inner policy object into a fail-closed [`LivePolicyView`].
#[must_use]
pub fn parse_live_policy_json(value: &Value) -> Option<LivePolicyView> {
    let policy = match value.get("policy") {
        Some(inner) => inner.as_object()?,
        None => value.as_object()?,
    };
    let generation = policy.get("generation").and_then(Value::as_u64)?;
    let autonomous_reconcile = policy
        .get("autonomous_reconcile")
        .and_then(Value::as_bool)?;
    let auto_remediate = policy.get("auto_remediate").and_then(Value::as_bool)?;
    let mut machine_slot_overrides = BTreeMap::new();
    if let Some(raw_overrides) = policy.get("machine_slot_overrides") {
        let map = raw_overrides.as_object()?;
        for (raw_key, raw_slots) in map {
            let machine = raw_key.trim();
            if machine.is_empty() || machine.chars().any(char::is_control) {
                return None;
            }
            let slots = raw_slots
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n <= MAX_MACHINE_SLOT_CAP)?;
            machine_slot_overrides.insert(machine.to_owned(), slots);
        }
    }
    Some(LivePolicyView {
        generation,
        autonomous_reconcile,
        auto_remediate,
        machine_slot_overrides,
    })
}

/// Parse a `POST /v1/compute/scale/plan` (`{"decision": ...}`),
/// `POST /v1/compute/scale/apply` (`{"report": {"decision": ...}}`), or raw
/// decision JSON payload into a fail-closed [`AutoscaleDecisionView`].
#[must_use]
pub fn parse_autoscale_decision_json(value: &Value) -> Option<AutoscaleDecisionView> {
    let decision = if let Some(report) = value.get("report") {
        report.get("decision")?
    } else if let Some(inner) = value.get("decision") {
        inner
    } else {
        value
    };
    if !decision.is_object() {
        return None;
    }
    let pool_id = non_empty_clean_str(decision, "pool_id")?.to_owned();
    let action = non_empty_clean_str(decision, "action")?;
    let reason = non_empty_clean_str(decision, "reason")?.to_owned();
    let (delta, current_workers, target_workers) = match action {
        "scale_up" | "scale_down" => {
            let delta = opt_u32(decision, "delta")?;
            let current_workers = opt_u32(decision, "current_workers")?;
            let target_workers = opt_u32(decision, "target_workers")?;
            (delta, current_workers, target_workers)
        }
        "hold" => {
            let current_workers = opt_u32(decision, "current_workers")?;
            (0, current_workers, current_workers)
        }
        "cooldown_active" => {
            let _retry_after_ms = decision.get("retry_after_ms").and_then(Value::as_u64)?;
            let current_workers = opt_u32(decision, "current_workers").unwrap_or(0);
            (0, current_workers, current_workers)
        }
        "budget_capped" => {
            let current_workers = opt_u32(decision, "current_workers")?;
            let _max_affordable = opt_u32(decision, "max_affordable_workers")?;
            (0, current_workers, current_workers)
        }
        _ => return None,
    };
    Some(AutoscaleDecisionView {
        pool_id,
        action: action.to_owned(),
        delta,
        current_workers,
        target_workers,
        reason,
    })
}

#[must_use]
pub fn parse_claims_json(value: &Value) -> Vec<ClaimRow> {
    fleet_snapshot::parse_claims_json(&value.to_string())
}

#[must_use]
pub fn parse_work_json(value: &Value) -> Vec<WorkRow> {
    fleet_snapshot::parse_work_json(&value.to_string())
}

#[must_use]
pub fn parse_windows_json(machine: &str, value: &Value) -> Vec<PaneRow> {
    fleet_snapshot::parse_windows_json(machine, &value.to_string())
}

#[must_use]
pub fn parse_attempts_json(value: &Value) -> Vec<AttemptRow> {
    let Some(rows) = value.get("attempts").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .map(|a| {
            let attempt_id = a
                .get("attempt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let repository = a
                .get("repository")
                .and_then(Value::as_str)
                .unwrap_or("repo")
                .to_owned();
            let phase = a
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let fence = a.get("fence").and_then(Value::as_u64).unwrap_or(0);
            let machine = a
                .pointer("/session/machine")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let agent_name = a
                .pointer("/session/agent_name")
                .and_then(Value::as_str)
                .unwrap_or("agent")
                .to_owned();
            let kind = a
                .pointer("/session/kind")
                .and_then(Value::as_str)
                .unwrap_or("agent")
                .to_owned();
            AttemptRow {
                attempt_id,
                repository,
                phase,
                machine,
                agent_name,
                kind,
                fence,
            }
        })
        .collect()
}

/// Pure offline workflow-equivalence & 4-version `(O, A, B, M)` semantic-merge
/// checker so Egglog verification works even when disconnected from `kiln.blr.dev`.
pub fn verify_egglog_offline(payload_json: &str) -> Result<String, String> {
    let parsed: Value =
        serde_json::from_str(payload_json).map_err(|err| format!("Invalid JSON: {err}"))?;
    let mode = parsed.get("mode").and_then(Value::as_str).ok_or_else(|| {
        "Missing `mode` (expected workflow_equivalence or semantic_merge)".to_owned()
    })?;
    match mode {
        "workflow_equivalence" => {
            let old = parsed
                .get("old")
                .ok_or_else(|| "Missing `old` workflow object".to_owned())?;
            let new = parsed
                .get("new")
                .ok_or_else(|| "Missing `new` workflow object".to_owned())?;
            let c_old = canonicalize_workflow(old);
            let c_new = canonicalize_workflow(new);
            let verdict = if c_old == c_new {
                "verified"
            } else {
                "counterexample"
            };
            let receipt = serde_json::json!({
                "engine": "local-offline-canonicalizer",
                "mode": "workflow_equivalence",
                "verdict": verdict,
                "equivalent": c_old == c_new,
                "non_claim": "Local offline structural/set-invariant equivalence check; use remote POST /api/verify/egglog for full e-graph proof receipts."
            });
            serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())
        }
        "semantic_merge" => {
            let o = parsed
                .get("base")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `base`".to_owned())?;
            let a = parsed
                .get("variant_a")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `variant_a`".to_owned())?;
            let b = parsed
                .get("variant_b")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `variant_b`".to_owned())?;
            let m = parsed
                .get("candidate")
                .and_then(Value::as_object)
                .ok_or_else(|| "Missing object `candidate`".to_owned())?;
            let mut keys = std::collections::BTreeSet::new();
            for map in [o, a, b, m] {
                for k in map.keys() {
                    keys.insert(k.as_str());
                }
            }
            let mut counterexamples = Vec::new();
            for k in keys {
                let (vo, va, vb, vm) = (o.get(k), a.get(k), b.get(k), m.get(k));
                if va != vo && vb != vo && va != vb {
                    counterexamples.push(format!(
                        "key `{k}`: conflicting edits in variant_a and variant_b"
                    ));
                } else if va != vo && vm != va {
                    counterexamples.push(format!("key `{k}`: variant_a edit dropped in candidate"));
                } else if vb != vo && vm != vb {
                    counterexamples.push(format!("key `{k}`: variant_b edit dropped in candidate"));
                } else if va == vo && vb == vo && vm != vo {
                    counterexamples.push(format!(
                        "key `{k}`: unrequested drift introduced in candidate"
                    ));
                }
            }
            let verdict = if counterexamples.is_empty() {
                "verified"
            } else {
                "counterexample"
            };
            let receipt = serde_json::json!({
                "engine": "local-offline-4version-merge",
                "mode": "semantic_merge",
                "verdict": verdict,
                "counterexamples": counterexamples,
            });
            serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())
        }
        other => Err(format!("Unsupported mode `{other}`")),
    }
}

fn canonicalize_workflow(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if k == "depends_on"
                    && let Some(arr) = v.as_array()
                {
                    let mut set: Vec<String> = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect();
                    set.sort();
                    set.dedup();
                    out.insert(
                        k.clone(),
                        Value::Array(set.into_iter().map(Value::String).collect()),
                    );
                } else {
                    out.insert(k.clone(), canonicalize_workflow(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_workflow).collect()),
        other => other.clone(),
    }
}

/// Format a crisp headless summary for `--once` smoke mode.
#[must_use]
pub fn format_plain_snapshot(url: &str, snap: &CockpitSnapshot) -> String {
    let mut out = String::new();
    let oidc_tag = match &snap.workload_identity {
        Some(wi) => format!(
            " · oidc: {} ({}k)",
            wi.active_kid.as_deref().unwrap_or("none"),
            wi.key_count
        ),
        None => String::new(),
    };
    out.push_str(&format!(
        "KILN COCKPIT GUI --once ({url}) · RV:{} · dispatch: {} · machines: {} · claims: {} · work: {} · panes: {} · finalizers: {} · tokens: {} · approvals: {}{oidc_tag}\n",
        snap.head_rv,
        snap.dispatch_state,
        snap.machines.len(),
        snap.claims.len(),
        snap.work.len(),
        snap.panes.len(),
        snap.finalizers.len(),
        snap.tokens.len(),
        snap.approvals.len(),
    ));
    if let Some(err) = &snap.error {
        out.push_str(&format!("ERROR: {err}\n"));
        return out;
    }
    for m in &snap.machines {
        let state = if m.draining {
            "draining"
        } else {
            m.health.as_str()
        };
        let drift = m.drift_state.as_deref().unwrap_or("unknown");
        let cordon = if m.cordon_reason.is_some() {
            " [CORDONED]"
        } else {
            ""
        };
        let pressure = match (m.cpu_pct, m.mem_pct, m.gpu_pct) {
            (Some(c), Some(mem), Some(g)) => format!("CPU {c}% · RAM {mem}% · GPU {g}%"),
            (Some(c), Some(mem), None) => format!("CPU {c}% · RAM {mem}%"),
            _ => "no pressure sample".to_owned(),
        };
        out.push_str(&format!(
            "  - {:<18} {:<11} [{drift}]{cordon} taints={} {pressure} (slots {}/{})\n",
            m.name, state, m.taint_count, m.free_slots, m.cap_slots
        ));
    }
    out
}

/// Summarize all valid OSC 7501 reports found inside a captured terminal stream
/// using `kiln_ui_core::terminal_protocol`.
#[must_use]
pub fn summarize_pane_osc7501(stream: &str) -> Option<String> {
    let events = extract_osc7501_sequences(stream);
    if events.is_empty() {
        return None;
    }
    let mut store = ProgramStatusStore::default();
    events.into_iter().for_each(|ev| store.apply(ev));
    let active = store.active_records();
    if active.is_empty() {
        return Some("OSC 7501: cleared".to_owned());
    }
    let summary = active
        .into_iter()
        .map(|rec| {
            let app = store.effective_app(rec.id.as_deref()).unwrap_or("agent");
            match rec.msg.as_deref().filter(|m| !m.is_empty()) {
                Some(msg) => format!("{app}:{} ({msg})", rec.state.as_str()),
                None => format!("{app}:{}", rec.state.as_str()),
            }
        })
        .collect::<Vec<_>>()
        .join(" | ");
    Some(format!("OSC 7501: {summary}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freshness_guard_blocks_stale_and_unobserved_snapshots() {
        assert!(check_freshness(0, 10_000).is_err());
        assert_eq!(check_freshness(10_000, 25_000), Ok(15_000));
        assert!(check_freshness(10_000, 45_000).is_err());
    }

    #[test]
    fn parses_machines_claims_work_and_osc7501_pane_status() {
        let m = serde_json::json!({
            "machines": [{
                "machine": "aspen3",
                "health": "available",
                "draining": false,
                "pressure": { "cpu_permille": 297, "memory_permille": 643, "overloaded": false },
                "slots": { "omp": { "free": 2, "capacity": 2 } }
            }]
        });
        let rows = parse_machines_json(&m);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows.first().and_then(|r| r.cpu_pct), Some(29));
        assert_eq!(rows.first().map(|r| r.free_slots), Some(2));

        let pane =
            "build output\x1b]7501;state=blocked:kind=permission:app=omp:msg=QXBwcm92ZT8=\x1b\\";
        assert_eq!(
            summarize_pane_osc7501(pane),
            Some("OSC 7501: omp:blocked (Approve?)".to_owned())
        );

        // Control char in decoded msg ("a\nb" -> "YQpi") rejected fail-closed
        assert_eq!(
            summarize_pane_osc7501("\x1b]7501;state=working:msg=YQpi\x1b\\"),
            None
        );
    }

    #[test]
    fn offline_egglog_verifier_proves_equivalence_and_catches_merge_drift() {
        let ok_wf = verify_egglog_offline(SAMPLE_EGGLOG_WORKFLOW).unwrap_or_default();
        assert!(ok_wf.contains("\"verified\""));

        let ok_merge = verify_egglog_offline(SAMPLE_EGGLOG_MERGE).unwrap_or_default();
        assert!(ok_merge.contains("\"verified\""));

        let bad_merge = verify_egglog_offline(
            r#"{"mode":"semantic_merge","base":{"a":1},"variant_a":{"a":2},"variant_b":{"a":1},"candidate":{"a":1}}"#,
        )
        .unwrap_or_default();
        assert!(bad_merge.contains("\"counterexample\""));
    }

    #[test]
    fn gauge_animator_eases_at_60fps_and_settles_to_zero_idle() {
        let mut anim = GaugeAnimator::default();
        let initial = vec![MachineRow {
            name: "aspen3".into(),
            cpu_pct: Some(10),
            mem_pct: Some(50),
            ..MachineRow::default()
        }];
        anim.set_targets(&initial);
        assert!(!anim.is_animating());

        let updated = vec![MachineRow {
            name: "aspen3".into(),
            cpu_pct: Some(80),
            mem_pct: Some(50),
            ..MachineRow::default()
        }];
        anim.set_targets(&updated);
        assert!(anim.is_animating());
        anim.step(TARGET_FRAME_SECS);
        let mid = anim.display("aspen3", "cpu", 80);
        assert!(mid > 10.0 && mid < 80.0);

        for _ in 0..40 {
            anim.step(TARGET_FRAME_SECS);
        }
        assert!(!anim.is_animating());
        assert!((anim.display("aspen3", "cpu", 80) - 80.0).abs() < 0.01);
    }

    #[test]
    fn parses_unified_snapshot_drift_cordon_taints_slots_and_finalizers() {
        let raw = r#"{
            "head_rv": 42,
            "machines": {
                "machines": [
                    {
                        "machine": "aspen3",
                        "health": "available",
                        "draining": true,
                        "pressure": { "cpu_permille": 350, "memory_permille": 610, "overloaded": false },
                        "slots": { "omp": { "free": 1, "capacity": 4 } },
                        "cordon": { "Cordoned": { "reason": "deploying kernel", "since_ms": 1, "drain_deadline_ms": 2 } },
                        "taints": [{ "key": "gpu", "value": "rocm", "effect": "NoSchedule" }]
                    },
                    {
                        "machine": "aspen1",
                        "health": "available",
                        "draining": false,
                        "slots": { "omp": { "free": 2, "capacity": 2 } }
                    }
                ]
            },
            "drift": {
                "aspen3": { "drift": { "state": "drifted" } },
                "aspen1": { "drift": { "state": "in_sync" } }
            },
            "claims": { "claims": [] },
            "work": { "ranked": [], "blocked": [] },
            "attempts": {
                "attempts": [{
                    "attempt": "att-1",
                    "repository": "onixresearch/kiln",
                    "phase": "running",
                    "fence": 9,
                    "session": { "machine": "aspen1", "agent_name": "eco", "kind": "omp" }
                }]
            },
            "finalizers": {
                "att-2": {
                    "phase": {
                        "phase": "finalizer_stuck",
                        "stuck_key": "worktree_pruned",
                        "last_error": "dirty tree"
                    },
                    "pending": ["worktree_pruned"]
                }
            }
        }"#;

        let snap = parse_snapshot_json(raw, 12_345);
        assert!(snap.is_some());
        let Some(snap) = snap else {
            return;
        };
        assert_eq!(snap.head_rv, 42);
        assert_eq!(snap.observed_at_ms, 12_345);
        assert_eq!(snap.machines.len(), 2);
        assert_eq!(snap.attempts.len(), 1);
        assert_eq!(snap.finalizers.len(), 1);

        let Some(aspen3) = snap.machines.first() else {
            return;
        };
        assert_eq!(aspen3.name, "aspen3");
        assert_eq!(aspen3.drift_state.as_deref(), Some("drifted"));
        assert_eq!(aspen3.cordon_reason.as_deref(), Some("deploying kernel"));
        assert_eq!(aspen3.taint_count, 1);
        assert_eq!(aspen3.free_slots, 1);
        assert_eq!(aspen3.cap_slots, 4);

        let Some(aspen1) = snap.machines.get(1) else {
            return;
        };
        assert_eq!(aspen1.drift_state.as_deref(), Some("in_sync"));
        assert_eq!(aspen1.cordon_reason, None);
        assert_eq!(aspen1.taint_count, 0);

        let Some(fin) = snap.finalizers.first() else {
            return;
        };
        assert_eq!(fin.attempt, "att-2");
        assert_eq!(fin.phase, "finalizer_stuck");
        assert_eq!(fin.pending_count, 1);
        assert_eq!(fin.stuck_key.as_deref(), Some("worktree_pruned"));
        assert_eq!(fin.last_error.as_deref(), Some("dirty tree"));

        let cordon_msg = PendingMutation::CordonMachine {
            machine: "aspen3".to_owned(),
            cordon: true,
            reason: "maintenance".to_owned(),
        };
        assert!(cordon_msg.summary().contains("CORDON host 'aspen3'"));
    }

    #[test]
    fn parses_watch_batches_and_410_resync_required() {
        let unchanged_raw = r#"{"head_rv":42,"events":[]}"#;
        let unchanged = parse_watch_json(unchanged_raw);
        assert!(unchanged.is_some());
        if let Some(batch) = unchanged {
            assert!(!should_refetch_after_watch(42, &batch));
            assert!(should_refetch_after_watch(41, &batch));
        }

        let delta_raw = r#"{"head_rv":43,"events":[{"rv":43,"kind":"modified","resource":"machine_cordon","key":"aspen3"}]}"#;
        let delta = parse_watch_json(delta_raw);
        assert!(delta.is_some());
        if let Some(batch) = delta {
            assert!(!batch.resync_required);
            assert_eq!(batch.head_rv, 43);
            assert_eq!(batch.events.len(), 1);
            assert!(should_refetch_after_watch(42, &batch));
        }

        let gone_raw = r#"{"code":"resync_required","current_head_rv":99}"#;
        let gone = parse_watch_json(gone_raw);
        assert!(gone.is_some());
        if let Some(batch) = gone {
            assert!(batch.resync_required);
            assert_eq!(batch.head_rv, 99);
            assert!(should_refetch_after_watch(99, &batch));
        }
    }

    #[test]
    fn parses_reconcile_plan_summary_including_halt_and_finalizer_counts() {
        let plan_json = serde_json::json!({
            "observed_ms": 999,
            "dry_run": true,
            "drift_plan": {
                "actions": [
                    { "acquire_deploy_claim": { "machine": "aspen3", "target_rev": "abc", "spec_generation": 2 } },
                    { "halt_rollout": { "reason": { "degraded_hosts": { "hosts": ["aspen2"] } } } }
                ],
                "in_sync_hosts": ["aspen1"],
                "drifted_hosts": ["aspen3"],
                "degraded_hosts": ["aspen2"],
                "unknown_hosts": []
            },
            "finalizer_plan": {
                "actions": [
                    { "execute_cleanup": { "attempt_id": "att-1", "key": "worktree_pruned", "attempt_number": 1 } }
                ],
                "terminating_attempts": 1,
                "stuck_attempts": 2
            }
        });

        let summary = parse_reconcile_plan_json(&plan_json);
        assert_eq!(
            summary,
            Some(ReconcilePlanSummary {
                dry_run: true,
                drift_action_count: 2,
                halted: true,
                halt_reason: Some("degraded hosts: aspen2".to_owned()),
                finalizer_action_count: 1,
                terminating_attempts: 1,
                stuck_attempts: 2,
                in_sync_count: 1,
                drifted_count: 1,
                degraded_count: 1,
            })
        );

        assert_eq!(
            parse_reconcile_plan_json(&serde_json::json!({"ok": true})),
            None
        );
    }

    #[test]
    fn parses_api_tokens_redacted_and_rejects_malformed() {
        let valid = serde_json::json!({
            "tokens": [
                {
                    "token_id": "tok_01",
                    "label": "deploy-bot",
                    "owner": "britton",
                    "role": "admin",
                    "allowed_repos": ["onixresearch/*", "brittonr/aspen"],
                    "digest_blake3": "should-never-be-stored",
                    "token": "kiln_secret_should_be_ignored",
                    "created_ms": 1_000,
                    "expires_ms": 2_000,
                    "revoked_at_ms": null
                },
                {
                    "token_id": "tok_02",
                    "label": "old-ci",
                    "owner": "ci-runner",
                    "role": "read_only",
                    "allowed_repos": [],
                    "created_ms": 500,
                    "expires_ms": 1_500,
                    "revoked_at_ms": 1_200
                },
                {
                    "token_id": "",
                    "owner": "bad",
                    "role": "admin"
                },
                {
                    "token_id": "tok_missing_role",
                    "owner": "bad"
                },
                "not-an-object"
            ]
        });

        let parsed = parse_tokens_json(&valid);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed.first(),
            Some(&ApiTokenView {
                token_id: "tok_01".to_owned(),
                label: "deploy-bot".to_owned(),
                owner: "britton".to_owned(),
                role: "admin".to_owned(),
                allowed_repos: vec!["onixresearch/*".to_owned(), "brittonr/aspen".to_owned()],
                created_ms: 1_000,
                expires_ms: 2_000,
                revoked_at_ms: None,
            })
        );
        assert_eq!(parsed.get(1).and_then(|t| t.revoked_at_ms), Some(1_200));

        let serialized = serde_json::to_string(&parsed).unwrap_or_default();
        assert!(!serialized.contains("should-never-be-stored"));
        assert!(!serialized.contains("kiln_secret_should_be_ignored"));

        // Empty / malformed payloads fail closed.
        assert!(parse_tokens_json(&serde_json::json!({})).is_empty());
        assert!(parse_tokens_json(&serde_json::json!({"tokens": "bad"})).is_empty());
        assert!(parse_tokens_json(&serde_json::json!({"tokens": [{}]})).is_empty());

        let revoke = PendingMutation::RevokeToken {
            token_id: "tok_01".to_owned(),
        };
        assert!(revoke.summary().contains("REVOKE API token 'tok_01'"));
    }

    #[test]
    fn parses_pr_approvals_and_rejects_malformed() {
        let valid = serde_json::json!({
            "approvals": [
                {
                    "approval_id": "apr_01",
                    "repository": "onixresearch/kiln",
                    "pull_request_number": 77,
                    "candidate_id": "cand-abc",
                    "revision": "deadbeef1234",
                    "author": "ext-dev",
                    "association": "first_time_contributor",
                    "status": "pending",
                    "decided_by": null,
                    "reason": null
                },
                {
                    "approval_id": "apr_02",
                    "repository": "onixresearch/kiln",
                    "pull_request_number": 78,
                    "candidate_id": "cand-def",
                    "revision": "cafebabe5678",
                    "author": "contrib",
                    "status": "approved",
                    "decided_by": "britton-desktop",
                    "reason": "reviewed diff"
                },
                {
                    "approval_id": "apr_missing_pr_num",
                    "repository": "onixresearch/kiln",
                    "candidate_id": "cand-bad",
                    "status": "pending"
                },
                {}
            ]
        });

        let parsed = parse_approvals_json(&valid);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed.first(),
            Some(&PrApprovalView {
                approval_id: "apr_01".to_owned(),
                repository: "onixresearch/kiln".to_owned(),
                pull_request_number: 77,
                candidate_id: "cand-abc".to_owned(),
                revision: "deadbeef1234".to_owned(),
                author: "ext-dev".to_owned(),
                status: "pending".to_owned(),
                decided_by: None,
                reason: None,
            })
        );
        assert_eq!(
            parsed.get(1).and_then(|a| a.decided_by.as_deref()),
            Some("britton-desktop")
        );
        assert_eq!(
            parsed.get(1).and_then(|a| a.reason.as_deref()),
            Some("reviewed diff")
        );

        // Empty / malformed payloads fail closed.
        assert!(parse_approvals_json(&serde_json::json!({})).is_empty());
        assert!(parse_approvals_json(&serde_json::json!({"approvals": null})).is_empty());

        let approve = PendingMutation::DecidePrApproval {
            approval_id: "apr_01".to_owned(),
            expected_candidate_id: "cand-abc".to_owned(),
            approve: true,
            reason: Some("lgtm".to_owned()),
        };
        assert!(approve.summary().contains("APPROVE PR gate 'apr_01'"));
        assert!(approve.summary().contains("cand-abc"));

        let reject = PendingMutation::DecidePrApproval {
            approval_id: "apr_01".to_owned(),
            expected_candidate_id: "cand-abc".to_owned(),
            approve: false,
            reason: None,
        };
        assert!(reject.summary().contains("REJECT PR gate 'apr_01'"));
    }

    #[test]
    fn parses_workload_identity_discovery_and_jwks_fail_closed() {
        let discovery = serde_json::json!({
            "issuer": "https://kiln.blr.dev",
            "jwks_uri": "https://kiln.blr.dev/.well-known/jwks.json",
            "id_token_signing_alg_values_supported": ["EdDSA"]
        });
        let jwks = serde_json::json!({
            "keys": [
                {
                    "kty": "OKP",
                    "crv": "Ed25519",
                    "use": "sig",
                    "alg": "EdDSA",
                    "kid": "0123456789abcdef",
                    "x": "abc"
                },
                {
                    "kty": "OKP",
                    "crv": "Ed25519",
                    "use": "sig",
                    "alg": "EdDSA",
                    "kid": "fedcba9876543210",
                    "x": "def"
                }
            ]
        });

        assert_eq!(
            parse_workload_identity_json(&discovery, &jwks),
            Some(WorkloadIdentityView {
                issuer: "https://kiln.blr.dev".to_owned(),
                jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
                key_count: 2,
                active_kid: Some("0123456789abcdef".to_owned()),
            })
        );

        // Empty keys array is still a valid JWKS document with 0 keys.
        assert_eq!(
            parse_workload_identity_json(&discovery, &serde_json::json!({ "keys": [] })),
            Some(WorkloadIdentityView {
                issuer: "https://kiln.blr.dev".to_owned(),
                jwks_uri: "https://kiln.blr.dev/.well-known/jwks.json".to_owned(),
                key_count: 0,
                active_kid: None,
            })
        );

        // Malformed / missing / non-http discovery or JWKS fails closed.
        assert_eq!(
            parse_workload_identity_json(&serde_json::json!({}), &jwks),
            None
        );
        assert_eq!(
            parse_workload_identity_json(
                &serde_json::json!({ "issuer": "ftp://bad", "jwks_uri": "https://kiln.blr.dev/jwks" }),
                &jwks
            ),
            None
        );
        assert_eq!(
            parse_workload_identity_json(&discovery, &serde_json::json!({})),
            None
        );
        assert_eq!(
            parse_workload_identity_json(&discovery, &serde_json::json!({ "keys": ["bad"] })),
            None
        );
    }

    #[test]
    fn parses_remediation_plan_decisions_and_rejects_malformed() {
        let enqueue = serde_json::json!({
            "fingerprint": "blake3:abcd1234",
            "decision": {
                "outcome": "enqueue_repair_work",
                "fingerprint": "blake3:abcd1234",
                "repository": "onixresearch/kiln",
                "branch": "main",
                "revision": "rev1",
                "candidate_id": "cand1",
                "attempt_number": 1,
                "prompt_summary": "Fix Nix eval error in flake.nix",
                "priority_label": "high"
            }
        });
        assert_eq!(
            parse_remediation_plan_json(&enqueue),
            Some(RemediationPreview {
                fingerprint: "blake3:abcd1234".to_owned(),
                action: "enqueue_repair_work".to_owned(),
                reason: "attempt #1 (high): Fix Nix eval error in flake.nix".to_owned(),
            })
        );

        let escalate = serde_json::json!({
            "fingerprint": "blake3:deadbeef",
            "decision": {
                "outcome": "escalate_operator",
                "fingerprint": "blake3:deadbeef",
                "reason": "deploy guard degraded on aspen3",
                "attempts_exhausted": 3
            }
        });
        assert_eq!(
            parse_remediation_plan_json(&escalate),
            Some(RemediationPreview {
                fingerprint: "blake3:deadbeef".to_owned(),
                action: "escalate_operator".to_owned(),
                reason: "deploy guard degraded on aspen3 (attempts exhausted: 3)".to_owned(),
            })
        );

        let cooldown = serde_json::json!({
            "fingerprint": "blake3:1111",
            "decision": {
                "outcome": "defer_cooldown",
                "fingerprint": "blake3:1111",
                "retry_after_ms": 120_000
            }
        });
        assert_eq!(
            parse_remediation_plan_json(&cooldown).map(|p| (p.action, p.reason)),
            Some((
                "defer_cooldown".to_owned(),
                "cooldown active (retry after 120s)".to_owned()
            ))
        );

        let duplicate = serde_json::json!({
            "fingerprint": "blake3:2222",
            "decision": {
                "outcome": "skip_active_duplicate",
                "fingerprint": "blake3:2222",
                "active_candidate_id": "cand-99"
            }
        });
        assert!(
            parse_remediation_plan_json(&duplicate).is_some_and(|p| p.action
                == "skip_active_duplicate"
                && p.reason.contains("cand-99"))
        );

        let branch_ineligible = serde_json::json!({
            "fingerprint": "blake3:3333",
            "decision": {
                "outcome": "branch_not_eligible",
                "branch": "wip/experiment"
            }
        });
        assert!(
            parse_remediation_plan_json(&branch_ineligible).is_some_and(|p| p.action
                == "branch_not_eligible"
                && p.reason.contains("wip/experiment"))
        );

        let disabled = serde_json::json!({
            "fingerprint": "blake3:4444",
            "decision": { "outcome": "disabled" }
        });
        assert!(parse_remediation_plan_json(&disabled).is_some_and(|p| p.action == "disabled"));

        // Malformed / missing / unknown outcome payloads fail closed.
        assert_eq!(parse_remediation_plan_json(&serde_json::json!({})), None);
        assert_eq!(
            parse_remediation_plan_json(
                &serde_json::json!({ "fingerprint": "fp", "decision": {} })
            ),
            None
        );
        assert_eq!(
            parse_remediation_plan_json(&serde_json::json!({
                "fingerprint": "fp",
                "decision": { "outcome": "unknown_variant" }
            })),
            None
        );
        assert_eq!(
            parse_remediation_plan_json(&serde_json::json!({
                "fingerprint": "",
                "decision": { "outcome": "disabled" }
            })),
            None
        );
    }

    #[test]
    fn sanitizes_bearer_token_and_rejects_crlf_and_control_chars() {
        assert_eq!(
            sanitize_bearer_token("  kiln_0123456789abcdef01234567  "),
            Some("kiln_0123456789abcdef01234567".to_owned())
        );
        assert_eq!(sanitize_bearer_token(""), None);
        assert_eq!(sanitize_bearer_token("   \t  "), None);
        assert_eq!(sanitize_bearer_token("kiln_abc\r\nX-Injected: 1"), None);
        assert_eq!(sanitize_bearer_token("kiln_abc\n"), None);
        assert_eq!(sanitize_bearer_token("kiln_abc\x00def"), None);
        assert_eq!(sanitize_bearer_token("kiln_abc def"), None);
    }

    #[test]
    fn cockpit_snapshot_serde_defaults_backward_compatible() {
        let legacy_json = serde_json::json!({
            "machines": [],
            "claims": [],
            "work": [],
            "attempts": [],
            "panes": [],
            "dispatch_state": "running",
            "error": null,
            "observed_at_ms": 123,
            "head_rv": 7,
            "finalizers": [],
            "reconcile_plan": null
        });
        let decoded: Result<CockpitSnapshot, _> = serde_json::from_value(legacy_json);
        assert!(decoded.is_ok());
        if let Ok(snap) = decoded {
            assert!(snap.tokens.is_empty());
            assert!(snap.approvals.is_empty());
            assert_eq!(snap.workload_identity, None);
        }
    }

    #[test]
    fn parses_live_policy_json_and_rejects_malformed() {
        let envelope = serde_json::json!({
            "policy": {
                "generation": 4,
                "autonomous_reconcile": true,
                "auto_remediate": false,
                "machine_slot_overrides": {
                    "aspen3": 6,
                    "aspen1": 2
                },
                "tick_ms": 5_000,
                "updated_ms": 123_456
            }
        });
        let mut expected_overrides = BTreeMap::new();
        expected_overrides.insert("aspen1".to_owned(), 2);
        expected_overrides.insert("aspen3".to_owned(), 6);
        assert_eq!(
            parse_live_policy_json(&envelope),
            Some(LivePolicyView {
                generation: 4,
                autonomous_reconcile: true,
                auto_remediate: false,
                machine_slot_overrides: expected_overrides,
            })
        );

        // Direct policy object without overrides defaults machine_slot_overrides to empty.
        let direct = serde_json::json!({
            "generation": 0,
            "autonomous_reconcile": false,
            "auto_remediate": true
        });
        assert_eq!(
            parse_live_policy_json(&direct),
            Some(LivePolicyView {
                generation: 0,
                autonomous_reconcile: false,
                auto_remediate: true,
                machine_slot_overrides: BTreeMap::new(),
            })
        );

        // Negative cases fail closed.
        assert_eq!(parse_live_policy_json(&serde_json::json!({})), None);
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({ "policy": "not-an-object" })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true
                }
            })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true,
                    "auto_remediate": false,
                    "machine_slot_overrides": { "aspen3": 999 }
                }
            })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true,
                    "auto_remediate": false,
                    "machine_slot_overrides": { "": 2 }
                }
            })),
            None
        );
        assert_eq!(
            parse_live_policy_json(&serde_json::json!({
                "policy": {
                    "generation": 1,
                    "autonomous_reconcile": true,
                    "auto_remediate": false,
                    "machine_slot_overrides": ["bad"]
                }
            })),
            None
        );
    }

    #[test]
    fn parses_autoscale_decision_variants_and_rejects_malformed() {
        let scale_up = serde_json::json!({
            "decision": {
                "action": "scale_up",
                "pool_id": "nix-builders",
                "delta": 2,
                "current_workers": 1,
                "target_workers": 3,
                "estimated_hourly_cents": 300,
                "reason": "scaling up by 2 to 3 workers"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&scale_up),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "scale_up".to_owned(),
                delta: 2,
                current_workers: 1,
                target_workers: 3,
                reason: "scaling up by 2 to 3 workers".to_owned(),
            })
        );

        let apply_scale_down = serde_json::json!({
            "report": {
                "pool_id": "nix-builders",
                "provider": "micro_vm_pool",
                "applied": true,
                "provisioned": [],
                "retired": ["w-1", "w-2"],
                "decision": {
                    "action": "scale_down",
                    "pool_id": "nix-builders",
                    "delta": 2,
                    "current_workers": 3,
                    "target_workers": 1,
                    "estimated_hourly_cents": 100,
                    "reason": "scaling down 2 idle workers to 1"
                }
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&apply_scale_down),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "scale_down".to_owned(),
                delta: 2,
                current_workers: 3,
                target_workers: 1,
                reason: "scaling down 2 idle workers to 1".to_owned(),
            })
        );

        let hold = serde_json::json!({
            "decision": {
                "action": "hold",
                "pool_id": "nix-builders",
                "current_workers": 2,
                "reason": "holding at 2 workers"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&hold),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "hold".to_owned(),
                delta: 0,
                current_workers: 2,
                target_workers: 2,
                reason: "holding at 2 workers".to_owned(),
            })
        );

        let cooldown = serde_json::json!({
            "decision": {
                "action": "cooldown_active",
                "pool_id": "nix-builders",
                "retry_after_ms": 20_000,
                "reason": "scale-up cooldown active"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&cooldown),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "cooldown_active".to_owned(),
                delta: 0,
                current_workers: 0,
                target_workers: 0,
                reason: "scale-up cooldown active".to_owned(),
            })
        );

        let budget_capped = serde_json::json!({
            "decision": {
                "action": "budget_capped",
                "pool_id": "nix-builders",
                "current_workers": 1,
                "max_affordable_workers": 1,
                "max_hourly_budget_cents": 100,
                "reason": "exceeds hourly budget ceiling"
            }
        });
        assert_eq!(
            parse_autoscale_decision_json(&budget_capped),
            Some(AutoscaleDecisionView {
                pool_id: "nix-builders".to_owned(),
                action: "budget_capped".to_owned(),
                delta: 0,
                current_workers: 1,
                target_workers: 1,
                reason: "exceeds hourly budget ceiling".to_owned(),
            })
        );

        // Negative cases fail closed.
        assert_eq!(parse_autoscale_decision_json(&serde_json::json!({})), None);
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({ "decision": "bad" })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "unknown_action",
                    "pool_id": "nix-builders",
                    "reason": "nope"
                }
            })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "scale_up",
                    "pool_id": "nix-builders",
                    "reason": "missing delta/workers"
                }
            })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "cooldown_active",
                    "pool_id": "nix-builders",
                    "reason": "missing retry_after_ms"
                }
            })),
            None
        );
        assert_eq!(
            parse_autoscale_decision_json(&serde_json::json!({
                "decision": {
                    "action": "hold",
                    "pool_id": "",
                    "current_workers": 1,
                    "reason": "empty pool"
                }
            })),
            None
        );
    }

    #[test]
    fn formats_live_sdlc_mutation_summaries_and_scale_payload() {
        let reload_disk = PendingMutation::ReloadConfig {
            machine_slot: None,
            autonomous_reconcile: None,
            auto_remediate: None,
            reload_from_disk: true,
        };
        assert!(reload_disk.summary().contains("reload from disk"));

        let reload_inline = PendingMutation::ReloadConfig {
            machine_slot: Some(("aspen3".to_owned(), 6)),
            autonomous_reconcile: Some(true),
            auto_remediate: Some(false),
            reload_from_disk: false,
        };
        let inline_summary = reload_inline.summary();
        assert!(inline_summary.contains("aspen3"));
        assert!(inline_summary.contains("max_slots=6"));
        assert!(inline_summary.contains("autonomous_reconcile=true"));
        assert!(inline_summary.contains("auto_remediate=false"));

        let reload_noop = PendingMutation::ReloadConfig {
            machine_slot: None,
            autonomous_reconcile: None,
            auto_remediate: None,
            reload_from_disk: false,
        };
        assert!(reload_noop.summary().contains("no-op"));

        let apply_rem = PendingMutation::ApplyRemediation {
            repository: "onixresearch/kiln".to_owned(),
            branch: "main".to_owned(),
            revision: "0123456789abcdef0123456789".to_owned(),
            candidate_id: "cand-42".to_owned(),
            gate_name: "cargo-test".to_owned(),
            error_summary: "assertion failed in smoke test".to_owned(),
        };
        let rem_summary = apply_rem.summary();
        assert!(rem_summary.contains("APPLY REMEDIATION"));
        assert!(rem_summary.contains("onixresearch/kiln"));
        assert!(rem_summary.contains("cand-42"));
        assert!(rem_summary.contains("cargo-test"));

        let apply_scale = PendingMutation::ApplyComputeScale {
            pool_id: "nix-builders".to_owned(),
            provider: "micro_vm_pool".to_owned(),
            min_workers: 1,
            max_workers: 8,
            queue_depth: 6,
            active_workers: 1,
            idle_workers: 0,
        };
        let scale_summary = apply_scale.summary();
        assert!(scale_summary.contains("APPLY COMPUTE SCALE"));
        assert!(scale_summary.contains("nix-builders"));
        assert!(scale_summary.contains("1..=8"));
        assert!(scale_summary.contains("queue=6"));

        let payload = build_compute_scale_payload(&ComputeScaleInput {
            pool_id: "nix-builders",
            provider: "micro_vm_pool",
            min_workers: 10,
            max_workers: 8,
            queue_depth: 4,
            active_workers: 2,
            idle_workers: 1,
            pressure_permille: 1_500,
        });
        assert_eq!(
            payload.pointer("/spec/min_workers").and_then(Value::as_u64),
            Some(8)
        );
        assert_eq!(
            payload
                .pointer("/observation/pressure_permille")
                .and_then(Value::as_u64),
            Some(1_000)
        );
    }
}
