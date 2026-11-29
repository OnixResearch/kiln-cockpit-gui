//! Pure functional core for `kiln-cockpit-gui`.
//!
//! Zero I/O, zero `iced` coupling. Delegates snapshot parsing, filter predicates,
//! freshness constants, and Rex OSC 7501 parsing to `kiln-ui-core` while owning
//! desktop-specific 60 FPS gauge interpolation and offline Egglog verification.

use std::collections::BTreeMap;

use kiln_ui_core::fleet_snapshot;
use kiln_ui_core::terminal_protocol::{ProgramStatusStore, extract_osc7501_sequences};
use serde_json::Value;

pub use kiln_ui_core::DEFAULT_NUDGE_TEMPLATE;
pub use kiln_ui_core::fleet_snapshot::{
    ClaimSnapshot as ClaimRow, CockpitSection as CockpitTab, PaneSnapshot as PaneRow,
    WorkSnapshot as WorkRow,
};
/// Kiln's authoritative 30-second snapshot freshness window for state mutations.
pub use kiln_ui_core::safety::CONTROL_FRESHNESS_MS;

/// Lease extension duration used by Claim Renew actions.
pub const CLAIM_RENEW_MINUTES: u64 = 30;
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

#[derive(Clone, Debug, Default, Eq, PartialEq)]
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
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AttemptRow {
    pub attempt_id: String,
    pub repository: String,
    pub phase: String,
    pub machine: String,
    pub agent_name: String,
    pub kind: String,
    pub fence: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CockpitSnapshot {
    pub machines: Vec<MachineRow>,
    pub claims: Vec<ClaimRow>,
    pub work: Vec<WorkRow>,
    pub attempts: Vec<AttemptRow>,
    pub panes: Vec<PaneRow>,
    pub dispatch_state: String,
    pub error: Option<String>,
    pub observed_at_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PendingMutation {
    DrainMachine {
        machine: String,
        draining: bool,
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

#[must_use]
pub fn parse_machines_json(value: &Value) -> Vec<MachineRow> {
    let snapshots = fleet_snapshot::parse_machines_json(&value.to_string());
    let slot_rows: Vec<(u64, u64)> = value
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
        .unwrap_or_default();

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
            }
        })
        .collect()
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
    out.push_str(&format!(
        "KILN COCKPIT GUI --once ({url}) · dispatch: {} · machines: {} · claims: {} · work: {} · panes: {}\n",
        snap.dispatch_state,
        snap.machines.len(),
        snap.claims.len(),
        snap.work.len(),
        snap.panes.len()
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
        let pressure = match (m.cpu_pct, m.mem_pct, m.gpu_pct) {
            (Some(c), Some(mem), Some(g)) => format!("CPU {c}% · RAM {mem}% · GPU {g}%"),
            (Some(c), Some(mem), None) => format!("CPU {c}% · RAM {mem}%"),
            _ => "no pressure sample".to_owned(),
        };
        out.push_str(&format!(
            "  - {:<18} {:<11} {pressure} (slots {}/{})\n",
            m.name, state, m.free_slots, m.cap_slots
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
}
