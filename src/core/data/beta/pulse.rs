//! Pure live Fleet Pulse telemetry projection (`kiln.fleet-pulse.v1`) for `GET /api/cockpit/pulse`
//! and SSE `event: fleet_pulse` on `GET /api/cockpit/events`.

/// Canonical wire schema identifier for `GET /api/cockpit/pulse` and `event: fleet_pulse`.
pub const FLEET_PULSE_SCHEMA_V1: &str = "kiln.fleet-pulse.v1";

/// Maximum active coding agents retained in [`FleetPulseSnapshot::active_agents`].
pub const MAX_PULSE_ACTIVE_AGENTS: usize = 64;

/// Maximum touched-file sample paths retained per [`ActiveAgentSummary`].
pub const MAX_PULSE_TOUCHED_SAMPLE: usize = 5;

/// Maximum host summaries retained in [`FleetPulseSnapshot::hosts`].
pub const MAX_PULSE_HOSTS: usize = 32;

/// Maximum `swarm-news` articles retained in [`FleetPulseSnapshot::swarm_news`].
pub const MAX_PULSE_SWARM_NEWS: usize = 20;

/// Maximum deploy/ship receipts retained in [`FleetPulseSnapshot::deploy_receipts`].
pub const MAX_PULSE_DEPLOY_RECEIPTS: usize = 12;

/// Maximum Lattice run summaries retained in [`FleetPulseSnapshot::lattice_runs`].
pub const MAX_PULSE_LATTICE_RUNS: usize = 12;

const MIB_PER_GIB: u64 = 1_024;
const HALF_GIB_MIB: u64 = 512;
const SECS_PER_MINUTE: u64 = 60;
const SECS_PER_HOUR: u64 = 3_600;
const PERCENT_SCALE: u128 = 100;
const COMMIT_SHORT_CHARS: usize = 10;
const PURPOSE_MAX_CHARS: usize = 96;

/// One active coding agent derived from a live `kiln-fleet` `/v1/claims` lease.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ActiveAgentSummary {
    #[serde(default = "crate::core::schema::empty_string")]
    pub claim_id: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub host: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub tool: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub session: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub target: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub primary_path: String,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub extra_scope_count: usize,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub touched_count: usize,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub touched_sample: Vec<String>,
    #[serde(default = "crate::core::schema::empty_string")]
    pub purpose: String,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub fence: u64,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub expires_in_secs: u64,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub renew_count: u64,
}

impl ActiveAgentSummary {
    /// Truncates `touched_sample` in place to [`MAX_PULSE_TOUCHED_SAMPLE`].
    pub fn enforce_bounds(&mut self) {
        self.touched_sample.truncate(MAX_PULSE_TOUCHED_SAMPLE);
    }

    /// Formats the repository/machine target and primary claimed path (`target/path (+N)`).
    #[must_use]
    pub fn format_scope_label(&self) -> String {
        let target = non_empty_or(&self.target, "fleet");
        let path = self.primary_path.trim();
        let base = if path.is_empty() || path == "." || path.eq_ignore_ascii_case("whole") {
            target.to_owned()
        } else {
            format!("{target} {path}")
        };
        if self.extra_scope_count > 0 {
            format!("{base} (+{})", self.extra_scope_count)
        } else {
            base
        }
    }

    /// Formats remaining lease TTL in compact operator units (`42m`, `1h15m`, `<1m`, `0m`).
    #[must_use]
    pub fn format_expires_label(&self) -> String {
        if self.expires_in_secs == 0 {
            return "0m".to_owned();
        }
        if self.expires_in_secs < SECS_PER_MINUTE {
            return "<1m".to_owned();
        }
        let mins = self.expires_in_secs / SECS_PER_MINUTE;
        if self.expires_in_secs < SECS_PER_HOUR {
            return format!("{mins}m");
        }
        let hours = self.expires_in_secs / SECS_PER_HOUR;
        let rem_mins = (self.expires_in_secs % SECS_PER_HOUR) / SECS_PER_MINUTE;
        if rem_mins == 0 {
            format!("{hours}h")
        } else {
            format!("{hours}h{rem_mins:02}m")
        }
    }

    /// Formats the canonical Mission Control readout:
    /// `[HOST] [TOOL] [REPO/SCOPE] — purpose · fence #N · expires in Xm · M files touched`.
    #[must_use]
    pub fn format_mission_line(&self) -> String {
        let host = non_empty_or(&self.host, "unknown-host");
        let tool = non_empty_or(&self.tool, "agent");
        let scope = self.format_scope_label();
        let purpose_raw = non_empty_or(&self.purpose, "active claim");
        let purpose = crate::core::abbreviate_id(purpose_raw, PURPOSE_MAX_CHARS);
        let exp = self.format_expires_label();
        let files_word = if self.touched_count == 1 {
            "file"
        } else {
            "files"
        };
        format!(
            "[{host}] [{tool}] [{scope}] — {purpose} · fence #{} · expires in {exp} · {} {files_word} touched",
            self.fence, self.touched_count
        )
    }

    /// Formats the trailing detail metadata when `host`/`tool`/`EXP` badges are rendered separately:
    /// `[REPO/SCOPE] — purpose · fence #N · M files touched`.
    #[must_use]
    pub fn format_detail_line(&self) -> String {
        let scope = self.format_scope_label();
        let purpose_raw = non_empty_or(&self.purpose, "active claim");
        let purpose = crate::core::abbreviate_id(purpose_raw, PURPOSE_MAX_CHARS);
        let files_word = if self.touched_count == 1 {
            "file"
        } else {
            "files"
        };
        format!(
            "[{scope}] — {purpose} · fence #{} · {} {files_word} touched",
            self.fence, self.touched_count
        )
    }
}

/// Merged live telemetry for one fleet host (`kiln.fleet-pulse.v1`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HostPulseSummary {
    #[serde(default = "crate::core::schema::empty_string", alias = "name")]
    pub host: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub health: String,
    #[serde(default = "crate::core::schema::bool_false")]
    pub ready: bool,
    #[serde(default = "crate::core::schema::bool_false")]
    pub draining: bool,
    #[serde(
        default = "crate::core::schema::zero_usize",
        alias = "active_agent_count"
    )]
    pub active_agents: usize,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub sessions: u64,
    #[serde(default = "crate::core::schema::none_option")]
    pub cpu_pct: Option<u8>,
    #[serde(default = "crate::core::schema::none_option", alias = "memory_pct")]
    pub mem_pct: Option<u8>,
    #[serde(default = "crate::core::schema::none_option")]
    pub gpu_util_pct: Option<u8>,
    #[serde(default = "crate::core::schema::none_option")]
    pub vram_used_mib: Option<u64>,
    #[serde(default = "crate::core::schema::none_option")]
    pub vram_total_mib: Option<u64>,
    #[serde(default = "crate::core::schema::zero_u32")]
    pub active_vms: u32,
    #[serde(default = "crate::core::schema::bool_false")]
    pub cas_http_online: bool,
    #[serde(default = "crate::core::schema::none_option")]
    pub current_system_gen: Option<String>,
    #[serde(default = "crate::core::schema::bool_false")]
    pub smoke_passed: bool,
    #[serde(default = "crate::core::schema::bool_false")]
    pub config_synced: bool,
}

impl HostPulseSummary {
    /// Operator-facing active agent load badge (`6 ACTIVE AGENTS`, `1 ACTIVE AGENT`, `0 ACTIVE AGENTS`).
    #[must_use]
    pub fn format_agents_badge(&self) -> String {
        if self.active_agents == 1 {
            "1 ACTIVE AGENT".to_owned()
        } else {
            format!("{} ACTIVE AGENTS", self.active_agents)
        }
    }

    /// Signal tone for active agent count (`Info` when active, `Queued` when idle).
    #[must_use]
    pub const fn agents_tone(&self) -> crate::core::SignalTone {
        if self.active_agents > 0 {
            crate::core::SignalTone::Info
        } else {
            crate::core::SignalTone::Queued
        }
    }

    /// Formats live host session count (`10 SESS`, `1 SESS`), returning `None` when zero.
    #[must_use]
    pub fn format_sessions_badge(&self) -> Option<String> {
        if self.sessions == 0 {
            None
        } else {
            Some(format!("{} SESS", self.sessions))
        }
    }

    /// Formats GPU utilization and VRAM GiB usage (`GPU 42% · VRAM 18/24G`) when reported.
    #[must_use]
    pub fn format_gpu_vram_readout(&self) -> Option<String> {
        let vram_part = match (self.vram_used_mib, self.vram_total_mib) {
            (Some(used_mib), Some(total_mib)) if total_mib > 0 => {
                let used_gib = mib_to_nearest_gib(used_mib);
                let total_gib = mib_to_nearest_gib(total_mib).max(1);
                Some(format!("VRAM {used_gib}/{total_gib}G"))
            }
            _ => None,
        };
        match (self.gpu_util_pct, vram_part) {
            (Some(gpu), Some(vram)) => Some(format!("GPU {}% · {vram}", gpu.min(100))),
            (Some(gpu), None) => Some(format!("GPU {}%", gpu.min(100))),
            (None, Some(vram)) => Some(vram),
            (None, None) => None,
        }
    }

    /// Computes whole-percentage VRAM utilization (`0..=100`) when VRAM totals are reported.
    #[must_use]
    pub fn vram_util_pct(&self) -> Option<u8> {
        let (Some(used), Some(total)) = (self.vram_used_mib, self.vram_total_mib) else {
            return None;
        };
        if total == 0 {
            return None;
        }
        let pct = u128::from(used)
            .saturating_mul(PERCENT_SCALE)
            .checked_div(u128::from(total))
            .unwrap_or(0)
            .min(PERCENT_SCALE);
        u8::try_from(pct).ok()
    }

    /// Formats active KVM/VMM guest count (`VMs: 2`).
    #[must_use]
    pub fn format_vms_badge(&self) -> String {
        format!("VMs: {}", self.active_vms)
    }

    /// Formats Tailscale Mantle CAS `:7780` status badge and signal tone.
    #[must_use]
    pub const fn cas_badge(&self) -> (&'static str, crate::core::SignalTone) {
        if self.cas_http_online {
            ("CAS :7780 ONLINE", crate::core::SignalTone::Success)
        } else {
            ("CAS :7780 STANDBY", crate::core::SignalTone::Queued)
        }
    }

    /// Returns `true` when host configuration is verified in sync (`config_synced` or `ready && smoke_passed`).
    #[must_use]
    pub const fn is_synced(&self) -> bool {
        self.config_synced || (self.ready && self.smoke_passed)
    }
}

/// Bounded summary of one `swarm-news` article (`bots.announce` / `bots.*`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SwarmNewsSummary {
    #[serde(default = "crate::core::schema::zero_u64", alias = "number")]
    pub article_num: u64,
    #[serde(default = "crate::core::schema::empty_string")]
    pub group: String,
    #[serde(default = "crate::core::schema::empty_string", alias = "from")]
    pub author: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub subject: String,
    #[serde(default = "crate::core::schema::empty_string", alias = "date")]
    pub posted_at: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub snippet: String,
}

impl SwarmNewsSummary {
    /// Formats a single-line swarm feed item: `[group] subject — author`.
    #[must_use]
    pub fn format_feed_line(&self) -> String {
        let group = non_empty_or(&self.group, "bots.announce");
        let subject = non_empty_or(&self.subject, "(no subject)");
        let author = non_empty_or(&self.author, "swarm");
        format!("[{group}] {subject} — {author}")
    }
}

/// Persisted deployment or service-ship receipt (`kiln.deploy-receipt.v1` or `kiln.ship-receipt.v1`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeployReceiptSummary {
    #[serde(default = "crate::core::schema::empty_string")]
    pub schema: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub host: String,
    #[serde(default = "crate::core::schema::none_option")]
    pub service: Option<String>,
    #[serde(default = "crate::core::schema::empty_string", alias = "timestamp")]
    pub timestamp_utc: String,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub timestamp_ms: u64,
    #[serde(default = "crate::core::schema::none_option", alias = "commit")]
    pub git_commit: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub fence: Option<u64>,
    #[serde(default = "crate::core::schema::bool_false")]
    pub smoke_passed: bool,
    #[serde(default = "crate::core::schema::none_option")]
    pub target_gen: Option<String>,
    #[serde(default = "crate::core::schema::empty_string")]
    pub receipt_digest: String,
}

impl DeployReceiptSummary {
    /// Formats a persisted deploy/ship receipt readout: `host · commit · smoke OK · timestamp`.
    #[must_use]
    pub fn format_receipt_line(&self) -> String {
        let host = non_empty_or(&self.host, "unknown-host");
        let target = match self.service.as_deref().map(str::trim) {
            Some(svc) if !svc.is_empty() => format!("{host}/{svc}"),
            _ => host.to_owned(),
        };
        let commit = self
            .git_commit
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || "--".to_owned(),
                |sha| sha.chars().take(COMMIT_SHORT_CHARS).collect::<String>(),
            );
        let smoke = if self.smoke_passed {
            "smoke OK"
        } else {
            "smoke FAIL"
        };
        let ts = if !self.timestamp_utc.trim().is_empty() {
            self.timestamp_utc.trim().to_owned()
        } else if self.timestamp_ms > 0 {
            crate::core::format_utc_hms_ms(self.timestamp_ms)
        } else {
            "--".to_owned()
        };
        format!("{target} · {commit} · {smoke} · {ts}")
    }

    /// Signal tone for smoke verification outcome.
    #[must_use]
    pub const fn smoke_tone(&self) -> crate::core::SignalTone {
        if self.smoke_passed {
            crate::core::SignalTone::Success
        } else {
            crate::core::SignalTone::Danger
        }
    }
}

/// Bounded summary of one persisted Lattice workflow DAG run.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LatticeRunSummary {
    #[serde(default = "crate::core::schema::empty_string")]
    pub run_id: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub workflow: String,
    #[serde(default = "crate::core::schema::empty_string", alias = "status")]
    pub verdict: String,
    #[serde(default = "crate::core::schema::zero_u32")]
    pub nodes_passed: u32,
    #[serde(default = "crate::core::schema::zero_u32")]
    pub nodes_total: u32,
    #[serde(default = "crate::core::schema::zero_u64", alias = "started_at_ms")]
    pub observed_at_ms: u64,
    #[serde(default = "crate::core::schema::none_option")]
    pub duration_ms: Option<u64>,
}

impl LatticeRunSummary {
    /// Formats a compact node-count badge (`6/6 NODES`), returning `None` when `nodes_total == 0`.
    #[must_use]
    pub fn format_nodes_badge(&self) -> Option<String> {
        if self.nodes_total == 0 {
            None
        } else {
            Some(format!("{}/{} NODES", self.nodes_passed, self.nodes_total))
        }
    }

    /// Formats a single-line Lattice run readout: `workflow · verdict · X/Y nodes`
    /// (omitting the node ratio when `nodes_total == 0`).
    #[must_use]
    pub fn format_run_line(&self) -> String {
        let workflow = non_empty_or(&self.workflow, "workflow.ncl");
        let verdict = non_empty_or(&self.verdict, "UNKNOWN").to_uppercase();
        if self.nodes_total == 0 {
            format!("{workflow} · {verdict}")
        } else {
            format!(
                "{workflow} · {verdict} · {}/{} nodes",
                self.nodes_passed, self.nodes_total
            )
        }
    }

    /// Signal tone for the Lattice run verdict.
    #[must_use]
    pub fn verdict_tone(&self) -> crate::core::SignalTone {
        let lower = self.verdict.trim().to_ascii_lowercase();
        match lower.as_str() {
            "pass" | "passed" | "ok" | "success" | "succeeded" => crate::core::SignalTone::Success,
            "running" | "in_progress" | "active" => crate::core::SignalTone::Info,
            "fail" | "failed" | "error" | "aborted" => crate::core::SignalTone::Danger,
            _ => crate::core::SignalTone::Warning,
        }
    }
}

/// Canonical live Fleet Pulse projection (`kiln.fleet-pulse.v1`) from `GET /api/cockpit/pulse`
/// and SSE `event: fleet_pulse`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FleetPulseSnapshot {
    #[serde(default = "crate::core::schema::empty_string")]
    pub schema: String,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub observed_at_ms: u64,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub active_agents: Vec<ActiveAgentSummary>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub hosts: Vec<HostPulseSummary>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub swarm_news: Vec<SwarmNewsSummary>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub deploy_receipts: Vec<DeployReceiptSummary>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub lattice_runs: Vec<LatticeRunSummary>,
}

impl FleetPulseSnapshot {
    /// Enforces all collection and nested sample bounds in place.
    pub fn enforce_bounds(&mut self) {
        self.active_agents.truncate(MAX_PULSE_ACTIVE_AGENTS);
        for agent in &mut self.active_agents {
            agent.enforce_bounds();
        }
        self.hosts.truncate(MAX_PULSE_HOSTS);
        self.swarm_news.truncate(MAX_PULSE_SWARM_NEWS);
        self.deploy_receipts.truncate(MAX_PULSE_DEPLOY_RECEIPTS);
        self.lattice_runs.truncate(MAX_PULSE_LATTICE_RUNS);
    }

    /// Resolves live [`HostPulseSummary`] for `machine_name` (exact case-insensitive match
    /// first, then `<host>-*` prefix match for descriptive machine aliases).
    #[must_use]
    pub fn host_pulse(&self, machine_name: &str) -> Option<&HostPulseSummary> {
        let trimmed = machine_name.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(exact) = self
            .hosts
            .iter()
            .find(|h| h.host.trim().eq_ignore_ascii_case(trimmed))
        {
            return Some(exact);
        }
        let target_lower = trimmed.to_ascii_lowercase();
        self.hosts.iter().find(|h| {
            let host_lower = h.host.trim().to_ascii_lowercase();
            !host_lower.is_empty() && target_lower.starts_with(&format!("{host_lower}-"))
        })
    }
}

/// Parses a `GET /api/cockpit/pulse` JSON object into [`FleetPulseSnapshot`].
///
/// Returns `None` fail-closed if `val` is not a JSON object, fails deserialization,
/// or declares an unrecognized non-empty `schema`.
#[must_use]
pub fn parse_fleet_pulse_json(val: &serde_json::Value) -> Option<FleetPulseSnapshot> {
    if !val.is_object() {
        return None;
    }
    let mut snap = serde_json::from_value::<FleetPulseSnapshot>(val.clone()).ok()?;
    if !snap.schema.is_empty() && snap.schema != FLEET_PULSE_SCHEMA_V1 {
        return None;
    }
    snap.enforce_bounds();
    Some(snap)
}

fn non_empty_or<'a>(raw: &'a str, fallback: &'a str) -> &'a str {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    }
}

const fn mib_to_nearest_gib(mib: u64) -> u64 {
    mib.saturating_add(HALF_GIB_MIB) / MIB_PER_GIB
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_canonical_pulse_wire_contract_and_aliases() {
        let raw = serde_json::json!({
            "schema": "kiln.fleet-pulse.v1",
            "observed_at_ms": 1_765_000_000_000u64,
            "active_agents": [{
                "claim_id": "ead00d6d23bab568",
                "host": "britton-desktop",
                "tool": "antigravity",
                "session": "agy-p6",
                "target": "onixresearch/kiln-cockpit-gui",
                "primary_path": "src",
                "extra_scope_count": 2,
                "touched_count": 5,
                "touched_sample": ["src/sse.rs", "src/views/factory/hosts.rs"],
                "purpose": "Wire live fleet-pulse Mission Control UI",
                "fence": 4162,
                "expires_in_secs": 2520,
                "renew_count": 1
            }],
            "hosts": [{
                "host": "britton-desktop",
                "health": "available",
                "ready": true,
                "draining": false,
                "active_agents": 6,
                "sessions": 4,
                "cpu_pct": 38,
                "mem_pct": 54,
                "gpu_util_pct": 42,
                "vram_used_mib": 18_432,
                "vram_total_mib": 24_576,
                "active_vms": 2,
                "cas_http_online": true,
                "current_system_gen": "nixos-system-britton-desktop-26.11",
                "smoke_passed": true,
                "config_synced": true
            }],
            "swarm_news": [{
                "article_num": 2094,
                "group": "bots.announce",
                "author": "antigravity on britton-desktop",
                "subject": "Starting Phase 6 Fleet-Truth Mission Control UI Swarm",
                "posted_at": "2026-12-05T21:32:27Z",
                "snippet": "Phase 6 swarm started"
            }],
            "deploy_receipts": [{
                "schema": "kiln.deploy-receipt.v1",
                "host": "britton-desktop",
                "timestamp_utc": "2026-12-05T21:18:17Z",
                "timestamp_ms": 1_764_969_497_000u64,
                "git_commit": "21078a501e05b0ae3b0608344ed5a978a2bc790c",
                "fence": 4154,
                "smoke_passed": true,
                "receipt_digest": "c82a9e0190e1"
            }],
            "lattice_runs": [{
                "run_id": "run-01",
                "workflow": "workflows/kiln-coevolution-gate.ncl",
                "verdict": "PASS",
                "nodes_passed": 6,
                "nodes_total": 6,
                "observed_at_ms": 1_764_969_500_000u64,
                "duration_ms": 14_200
            }]
        });

        let snap = parse_fleet_pulse_json(&raw).unwrap_or_default();
        assert_eq!(snap.schema, FLEET_PULSE_SCHEMA_V1);
        assert_eq!(snap.active_agents.len(), 1);
        let agent = snap.active_agents.first().cloned().unwrap_or_default();
        assert_eq!(
            agent.format_mission_line(),
            "[britton-desktop] [antigravity] [onixresearch/kiln-cockpit-gui src (+2)] — Wire live fleet-pulse Mission Control UI · fence #4162 · expires in 42m · 5 files touched"
        );
        assert_eq!(
            agent.format_detail_line(),
            "[onixresearch/kiln-cockpit-gui src (+2)] — Wire live fleet-pulse Mission Control UI · fence #4162 · 5 files touched"
        );

        let host = snap
            .host_pulse("britton-desktop-primary-workstation")
            .cloned()
            .unwrap_or_default();
        assert_eq!(host.format_agents_badge(), "6 ACTIVE AGENTS");
        assert_eq!(host.format_sessions_badge().as_deref(), Some("4 SESS"));
        assert_eq!(
            host.format_gpu_vram_readout().as_deref(),
            Some("GPU 42% · VRAM 18/24G")
        );
        assert_eq!(host.vram_util_pct(), Some(75));
        assert_eq!(host.format_vms_badge(), "VMs: 2");
        assert_eq!(
            host.cas_badge(),
            ("CAS :7780 ONLINE", crate::core::SignalTone::Success)
        );
        assert!(host.is_synced());

        let news = snap.swarm_news.first().cloned().unwrap_or_default();
        assert_eq!(
            news.format_feed_line(),
            "[bots.announce] Starting Phase 6 Fleet-Truth Mission Control UI Swarm — antigravity on britton-desktop"
        );

        let receipt = snap.deploy_receipts.first().cloned().unwrap_or_default();
        assert_eq!(
            receipt.format_receipt_line(),
            "britton-desktop · 21078a501e · smoke OK · 2026-12-05T21:18:17Z"
        );

        let run = snap.lattice_runs.first().cloned().unwrap_or_default();
        assert_eq!(
            run.format_run_line(),
            "workflows/kiln-coevolution-gate.ncl · PASS · 6/6 nodes"
        );
        assert_eq!(run.format_nodes_badge().as_deref(), Some("6/6 NODES"));
        assert_eq!(run.verdict_tone(), crate::core::SignalTone::Success);

        let zero_node_run = LatticeRunSummary {
            workflow: "workflows/kiln-ship-mantle.ncl".to_owned(),
            verdict: "PASS".to_owned(),
            nodes_passed: 0,
            nodes_total: 0,
            ..LatticeRunSummary::default()
        };
        assert_eq!(zero_node_run.format_nodes_badge(), None);
        assert_eq!(
            zero_node_run.format_run_line(),
            "workflows/kiln-ship-mantle.ncl · PASS"
        );
    }

    #[test]
    fn enforces_collection_bounds_and_rejects_bad_schemas() {
        assert_eq!(parse_fleet_pulse_json(&serde_json::json!(null)), None);
        assert_eq!(parse_fleet_pulse_json(&serde_json::json!([1, 2])), None);
        assert_eq!(
            parse_fleet_pulse_json(&serde_json::json!({ "schema": "kiln.wrong-schema.v9" })),
            None
        );

        let oversize = serde_json::json!({
            "schema": "kiln.fleet-pulse.v1",
            "active_agents": (0..(MAX_PULSE_ACTIVE_AGENTS + 5)).map(|idx| serde_json::json!({
                "claim_id": format!("c-{idx}"),
                "host": "aspen3",
                "tool": "omp",
                "touched_sample": ["a", "b", "c", "d", "e", "f", "g"]
            })).collect::<Vec<_>>(),
            "hosts": (0..(MAX_PULSE_HOSTS + 4)).map(|idx| serde_json::json!({
                "name": format!("host-{idx}"),
                "active_agent_count": 1,
                "memory_pct": 50
            })).collect::<Vec<_>>(),
            "swarm_news": (0..(MAX_PULSE_SWARM_NEWS + 4)).map(|idx| serde_json::json!({
                "number": idx,
                "group": "bots.announce",
                "from": "bot",
                "subject": "hi",
                "date": "2026-12-05T00:00:00Z"
            })).collect::<Vec<_>>(),
            "deploy_receipts": (0..(MAX_PULSE_DEPLOY_RECEIPTS + 3)).map(|idx| serde_json::json!({
                "host": format!("h-{idx}"),
                "commit": "abcdef123456",
                "timestamp": "2026-12-05T00:00:00Z",
                "smoke_passed": false
            })).collect::<Vec<_>>(),
            "lattice_runs": (0..(MAX_PULSE_LATTICE_RUNS + 3)).map(|idx| serde_json::json!({
                "workflow": format!("wf-{idx}.ncl"),
                "status": "failed",
                "nodes_passed": 2,
                "nodes_total": 5,
                "started_at_ms": 100
            })).collect::<Vec<_>>()
        });
        let snap = parse_fleet_pulse_json(&oversize).unwrap_or_default();
        assert_eq!(snap.active_agents.len(), MAX_PULSE_ACTIVE_AGENTS);
        assert_eq!(
            snap.active_agents
                .first()
                .map(|a| a.touched_sample.len())
                .unwrap_or(0),
            MAX_PULSE_TOUCHED_SAMPLE
        );
        assert_eq!(snap.hosts.len(), MAX_PULSE_HOSTS);
        assert_eq!(
            snap.hosts
                .first()
                .map(HostPulseSummary::format_agents_badge)
                .as_deref(),
            Some("1 ACTIVE AGENT")
        );
        assert_eq!(snap.swarm_news.len(), MAX_PULSE_SWARM_NEWS);
        assert_eq!(snap.deploy_receipts.len(), MAX_PULSE_DEPLOY_RECEIPTS);
        assert_eq!(snap.lattice_runs.len(), MAX_PULSE_LATTICE_RUNS);
        assert_eq!(
            snap.lattice_runs
                .first()
                .map(LatticeRunSummary::verdict_tone),
            Some(crate::core::SignalTone::Danger)
        );
    }

    #[test]
    fn formats_sessions_badge_for_zero_one_and_many() {
        let zero = HostPulseSummary::default();
        assert_eq!(zero.format_sessions_badge(), None);

        let one = HostPulseSummary {
            sessions: 1,
            ..HostPulseSummary::default()
        };
        assert_eq!(one.format_sessions_badge().as_deref(), Some("1 SESS"));

        let ten = HostPulseSummary {
            sessions: 10,
            ..HostPulseSummary::default()
        };
        assert_eq!(ten.format_sessions_badge().as_deref(), Some("10 SESS"));

        // Missing `sessions` field on older pulse JSON defaults cleanly to 0 -> None.
        let legacy = parse_fleet_pulse_json(&serde_json::json!({
            "schema": "kiln.fleet-pulse.v1",
            "hosts": [{ "host": "aspen1" }]
        }))
        .unwrap_or_default();
        assert_eq!(
            legacy
                .hosts
                .first()
                .and_then(HostPulseSummary::format_sessions_badge),
            None
        );
    }
}
