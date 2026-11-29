//! Pure functional core for `kiln-cockpit-gui`.
//!
//! Zero I/O, zero `iced` coupling. Owns snapshot parsing, the 30-second
//! `CONTROL_FRESHNESS_MS` fail-closed mutation safety guard, live filtering,
//! pending operator confirmation transitions, and Rex OSC 7501 parsing.

use std::collections::BTreeMap;

use serde_json::Value;

/// Kiln's authoritative 30-second snapshot freshness window for state mutations
/// (matching `kiln_ui_core::safety::CONTROL_FRESHNESS_MS`).
pub const CONTROL_FRESHNESS_MS: u64 = 30_000;
/// Lease extension duration used by Claim Renew actions.
pub const CLAIM_RENEW_MINUTES: u64 = 30;
/// Default local loopback `kiln-fleet` endpoint.
pub const DEFAULT_LOCAL_URL: &str = "http://127.0.0.1:8095";
/// Default tailnet/production Kiln Factory console endpoint.
pub const DEFAULT_REMOTE_URL: &str = "https://kiln.blr.dev";

const OSC_7501_MAX_BYTES: usize = 4_096;
const OSC_7501_MAX_KEY_BYTES: usize = 16;
const OSC_7501_MAX_MSG_ENCODED: usize = 2_732;
const OSC_7501_MAX_MSG_DECODED: usize = 2_048;
const OSC_7501_MAX_TITLE_ENCODED: usize = 256;
const OSC_7501_MAX_TITLE_DECODED: usize = 192;
const OSC_7501_MAX_ID_BYTES: usize = 128;
const OSC_7501_MAX_SEGMENT_BYTES: usize = 32;
const OSC_7501_MAX_ID_DEPTH: usize = 8;
const OSC_7501_MAX_RECORDS: usize = 256;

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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CockpitTab {
    #[default]
    Machines,
    Claims,
    Work,
    Panes,
    Egglog,
}

impl CockpitTab {
    pub const ALL: [Self; 5] = [
        Self::Machines,
        Self::Claims,
        Self::Work,
        Self::Panes,
        Self::Egglog,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Machines => "Machines",
            Self::Claims => "Claims",
            Self::Work => "Work Queue",
            Self::Panes => "Live Panes",
            Self::Egglog => "Egglog Verifier",
        }
    }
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
pub struct ClaimRow {
    pub identity: String,
    pub scope: String,
    pub holder: String,
    pub fence: u64,
    pub purpose: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorkRow {
    pub repository: String,
    pub title: String,
    pub priority: u64,
    pub blocked: bool,
    pub interactive: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PaneRow {
    pub machine: String,
    pub pane_id: String,
    pub title: String,
    pub command: String,
}

/// Default nudge template pre-filled into the Attempt Steering input (never blind 1-key fire).
pub const DEFAULT_NUDGE_TEMPLATE: &str =
    "Status check: summarize blockers or hand off current progress.";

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
    let q = filter.trim();
    if q.is_empty() {
        return true;
    }
    haystack
        .to_ascii_lowercase()
        .contains(&q.to_ascii_lowercase())
}

#[must_use]
pub fn parse_machines_json(value: &Value) -> Vec<MachineRow> {
    let Some(rows) = value.get("machines").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .map(|m| {
            let name = m
                .get("machine")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let health = m
                .get("health")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let draining = m.get("draining").and_then(Value::as_bool).unwrap_or(false);
            let pressure = m.get("pressure").and_then(Value::as_object);
            let cpu_pct = pressure
                .and_then(|p| p.get("cpu_permille"))
                .and_then(Value::as_u64)
                .map(|v| v / 10);
            let mem_pct = pressure
                .and_then(|p| p.get("memory_permille"))
                .and_then(Value::as_u64)
                .map(|v| v / 10);
            let gpu_pct = pressure
                .and_then(|p| p.get("gpu_permille"))
                .and_then(Value::as_u64)
                .map(|v| v / 10);
            let overloaded = pressure
                .and_then(|p| p.get("overloaded"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (free_slots, cap_slots) = m
                .get("slots")
                .and_then(Value::as_object)
                .map(|slots| {
                    slots.values().fold((0u64, 0u64), |(f, c), entry| {
                        let ef = entry.get("free").and_then(Value::as_u64).unwrap_or(0);
                        let ec = entry.get("capacity").and_then(Value::as_u64).unwrap_or(0);
                        (f.saturating_add(ef), c.saturating_add(ec))
                    })
                })
                .unwrap_or((0, 0));
            MachineRow {
                name,
                health,
                draining,
                cpu_pct,
                mem_pct,
                gpu_pct,
                overloaded,
                free_slots,
                cap_slots,
            }
        })
        .collect()
}

#[must_use]
pub fn parse_claims_json(value: &Value) -> Vec<ClaimRow> {
    let Some(rows) = value.get("claims").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .map(|c| {
            let identity = c
                .get("identity")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let scope = c
                .pointer("/scope/target/repository")
                .or_else(|| c.pointer("/scope/target/machine"))
                .and_then(Value::as_str)
                .unwrap_or("scope")
                .to_owned();
            let tool = c
                .pointer("/holder/tool")
                .and_then(Value::as_str)
                .unwrap_or("agent");
            let host = c
                .pointer("/holder/host")
                .and_then(Value::as_str)
                .unwrap_or("host");
            let fence = c.get("fence").and_then(Value::as_u64).unwrap_or(0);
            let purpose = c
                .get("purpose")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            ClaimRow {
                identity,
                scope,
                holder: format!("{tool}@{host}"),
                fence,
                purpose,
            }
        })
        .collect()
}

#[must_use]
pub fn parse_work_json(value: &Value) -> Vec<WorkRow> {
    let mut out = Vec::new();
    for (key, blocked) in [("ranked", false), ("blocked", true)] {
        if let Some(rows) = value.get(key).and_then(Value::as_array) {
            for w in rows {
                let repository = w
                    .get("repository")
                    .and_then(Value::as_str)
                    .unwrap_or("repo")
                    .to_owned();
                let title = w
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("(untitled)")
                    .to_owned();
                let priority = w.get("priority").and_then(Value::as_u64).unwrap_or(0);
                let interactive = w
                    .get("interactive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                out.push(WorkRow {
                    repository,
                    title,
                    priority,
                    blocked,
                    interactive,
                });
            }
        }
    }
    out
}

#[must_use]
pub fn parse_windows_json(machine: &str, value: &Value) -> Vec<PaneRow> {
    let Some(rows) = value.get("windows").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .map(|w| {
            let pane_id = w
                .get("pane_id")
                .or_else(|| w.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("pane")
                .to_owned();
            let title = w
                .get("title")
                .or_else(|| w.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let command = w
                .get("command")
                .or_else(|| w.get("current_command"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            PaneRow {
                machine: machine.to_owned(),
                pane_id,
                title,
                command,
            }
        })
        .collect()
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

/// Pure Rex OSC 7501 state extracted from captured Herdr pane text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OscState {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
    Clear,
}

impl OscState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Done => "done",
            Self::Blocked => "blocked",
            Self::Error => "error",
            Self::Clear => "clear",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OscStatusRecord {
    pub state: OscState,
    pub id: Option<String>,
    pub app: Option<String>,
    pub msg: Option<String>,
}

/// Summarize all valid OSC 7501 reports found inside a captured terminal stream.
#[must_use]
pub fn summarize_pane_osc7501(stream: &str) -> Option<String> {
    const PREFIX: &str = "\x1b]7501;";
    let mut records: BTreeMap<String, (u64, OscStatusRecord)> = BTreeMap::new();
    let mut tick = 0u64;
    let mut saw_any = false;
    let mut rest = stream;

    while let Some(start) = rest.find(PREFIX) {
        let after = rest.get(start + PREFIX.len()..).unwrap_or("");
        let st_pos = after.find("\x1b\\");
        let bel_pos = after.find('\x07');
        let (end, advance) = match (st_pos, bel_pos) {
            (Some(s), Some(b)) if s < b => (s, s + 2),
            (Some(_), Some(b)) => (b, b + 1),
            (Some(s), None) => (s, s + 2),
            (None, Some(b)) => (b, b + 1),
            (None, None) => break,
        };
        if let Some(body) = after.get(..end)
            && PREFIX.len() + body.len() + 2 <= OSC_7501_MAX_BYTES
            && let Some(rec) = parse_osc7501_body(body)
        {
            saw_any = true;
            tick = tick.saturating_add(1);
            if rec.state == OscState::Clear {
                match rec.id.as_deref() {
                    None => records.clear(),
                    Some(target) => {
                        let pfx = format!("{target}/");
                        records.retain(|k, _| k != target && !k.starts_with(&pfx));
                    }
                }
            } else {
                let key = rec.id.clone().unwrap_or_default();
                if !records.contains_key(&key)
                    && records.len() >= OSC_7501_MAX_RECORDS
                    && let Some(oldest) = records
                        .iter()
                        .min_by_key(|(_, (ts, _))| *ts)
                        .map(|(k, _)| k.clone())
                {
                    records.remove(&oldest);
                }
                records.insert(key, (tick, rec));
            }
        }
        rest = after.get(advance..).unwrap_or("");
    }

    if !saw_any {
        return None;
    }
    if records.is_empty() {
        return Some("OSC 7501: cleared".to_owned());
    }
    let parts: Vec<String> = records
        .values()
        .map(|(_, rec)| {
            let app = rec.app.as_deref().unwrap_or("agent");
            match rec.msg.as_deref() {
                Some(m) if !m.is_empty() => format!("{app}:{} ({m})", rec.state.as_str()),
                _ => format!("{app}:{}", rec.state.as_str()),
            }
        })
        .collect();
    Some(format!("OSC 7501: {}", parts.join(" | ")))
}

fn parse_osc7501_body(body: &str) -> Option<OscStatusRecord> {
    if body.len() > OSC_7501_MAX_BYTES || body.trim() == "?" {
        return None;
    }
    let mut state: Option<OscState> = None;
    let mut id: Option<String> = None;
    let mut app: Option<String> = None;
    let mut msg: Option<String> = None;

    for raw in body.split(':') {
        let Some((rk, rv)) = raw.split_once('=') else {
            continue;
        };
        let k = rk.trim();
        let v = rv.trim();
        if k.len() > OSC_7501_MAX_KEY_BYTES {
            return None;
        }
        if k.is_empty() || !k.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        if !v.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b',' | b'+' | b'/' | b'=' | b'-')
        }) {
            continue;
        }
        match k {
            "state" => {
                state = match v {
                    "idle" => Some(OscState::Idle),
                    "working" => Some(OscState::Working),
                    "done" => Some(OscState::Done),
                    "blocked" => Some(OscState::Blocked),
                    "error" => Some(OscState::Error),
                    "clear" => Some(OscState::Clear),
                    _ => return None,
                };
            }
            "id" => {
                if !valid_osc_id(v) {
                    return None;
                }
                id = Some(v.to_owned());
            }
            "app" => {
                app = valid_osc_segment(v).then(|| v.to_owned());
            }
            "title" => {
                if v.len() > OSC_7501_MAX_TITLE_ENCODED {
                    return None;
                }
                let decoded = base64_decode(v)?;
                if decoded.len() > OSC_7501_MAX_TITLE_DECODED {
                    return None;
                }
                let text = String::from_utf8(decoded).ok()?;
                if has_control_char(&text) {
                    return None;
                }
            }
            "msg" => {
                if v.len() > OSC_7501_MAX_MSG_ENCODED {
                    return None;
                }
                let decoded = base64_decode(v)?;
                if decoded.len() > OSC_7501_MAX_MSG_DECODED {
                    return None;
                }
                let text = String::from_utf8(decoded).ok()?;
                if has_control_char(&text) {
                    return None;
                }
                msg = Some(text);
            }
            _ => {}
        }
    }
    Some(OscStatusRecord {
        state: state?,
        id,
        app,
        msg,
    })
}

fn valid_osc_segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= OSC_7501_MAX_SEGMENT_BYTES
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'+' | b'-'))
}

fn valid_osc_id(id: &str) -> bool {
    if id.is_empty() || id.len() > OSC_7501_MAX_ID_BYTES {
        return false;
    }
    let mut depth = 0usize;
    for seg in id.split('/') {
        depth += 1;
        if depth > OSC_7501_MAX_ID_DEPTH || !valid_osc_segment(seg) {
            return false;
        }
    }
    true
}

fn has_control_char(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32, 0x00..=0x1F | 0x7F | 0x80..=0x9F))
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let mut pads = 0usize;
    let mut clean = bytes.len();
    while clean > 0 && bytes.get(clean - 1) == Some(&b'=') {
        pads += 1;
        clean -= 1;
    }
    if pads > 2 || (pads > 0 && !bytes.len().is_multiple_of(4)) || clean % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity((clean * 3) / 4);
    let mut i = 0usize;
    while i + 4 <= clean {
        let v0 = b64_val(*bytes.get(i)?)?;
        let v1 = b64_val(*bytes.get(i + 1)?)?;
        let v2 = b64_val(*bytes.get(i + 2)?)?;
        let v3 = b64_val(*bytes.get(i + 3)?)?;
        out.push((v0 << 2) | (v1 >> 4));
        out.push((v1 << 4) | (v2 >> 2));
        out.push((v2 << 6) | v3);
        i += 4;
    }
    match clean % 4 {
        2 => {
            let v0 = b64_val(*bytes.get(i)?)?;
            let v1 = b64_val(*bytes.get(i + 1)?)?;
            out.push((v0 << 2) | (v1 >> 4));
        }
        3 => {
            let v0 = b64_val(*bytes.get(i)?)?;
            let v1 = b64_val(*bytes.get(i + 1)?)?;
            let v2 = b64_val(*bytes.get(i + 2)?)?;
            out.push((v0 << 2) | (v1 >> 4));
            out.push((v1 << 4) | (v2 >> 2));
        }
        _ => {}
    }
    Some(out)
}

const fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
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
