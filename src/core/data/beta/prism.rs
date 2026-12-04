//! Machine, attempt, Herdr pane, reconcile plan, API token, and PR approval view types.

/// One typed Kubernetes-style machine condition parsed from `/status/conditions`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MachineConditionSummary {
    pub kind: String,
    pub status: String,
    #[serde(default = "crate::core::schema::none_option")]
    pub observed_generation: Option<u64>,
    #[serde(default = "crate::core::schema::empty_string")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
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
    #[serde(default = "crate::core::schema::none_option")]
    pub drift_detail: Option<String>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub conditions: Vec<MachineConditionSummary>,
    pub pause_reason: Option<String>,
    pub taint_count: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AttemptRow {
    pub attempt_id: String,
    pub repository: String,
    pub phase: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub state: String,
    pub machine: String,
    pub agent_name: String,
    pub kind: String,
    pub fence: u64,
    #[serde(default = "crate::core::schema::none_option")]
    pub pane_id: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub workspace_id: Option<String>,
}

/// Herdr pane scrollback viewport metrics returned by `GET /v1/machines/{host}/windows`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HerdrScrollMetrics {
    pub offset_from_bottom: u64,
    pub max_offset_from_bottom: u64,
    pub viewport_rows: u64,
}

/// Rich additive Herdr pane metadata parsed from `GET /v1/machines/{host}/windows`
/// alongside the base `kiln_ui_core::PaneSnapshot` (`PaneRow`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HerdrPaneMeta {
    pub machine: String,
    pub pane_id: String,
    pub workspace_id: String,
    pub tab_id: String,
    pub agent_status: Option<String>,
    pub agent: Option<String>,
    pub name: Option<String>,
    pub pane_label: Option<String>,
    pub cwd: Option<String>,
    pub foreground_cwd: Option<String>,
    pub focused: bool,
    pub seen: bool,
    pub terminal_title: Option<String>,
    pub terminal_title_stripped: Option<String>,
    pub scroll: Option<HerdrScrollMetrics>,
    pub revision: Option<u64>,
    pub terminal_id: Option<String>,
    /// OSC 7501 blocked sub-kind (`permission`, `question`, `auth`).
    #[serde(default = "crate::core::schema::none_option")]
    pub status_kind: Option<String>,
    /// Agent's own OSC 7501 status message.
    #[serde(default = "crate::core::schema::none_option")]
    pub status_msg: Option<String>,
    /// Optional OSC 7501 progress percentage (`0..=100`).
    #[serde(default = "crate::core::schema::none_option")]
    pub status_progress: Option<u8>,
    /// Unix epoch milliseconds when the agent status last transitioned.
    #[serde(default = "crate::core::schema::none_option")]
    pub status_ms: Option<u64>,
    /// Monotonic Herdr Core turn counter.
    #[serde(default = "crate::core::schema::none_option")]
    pub turn: Option<u64>,
    /// Turns elapsed since `herdr.seen` (`0` when caught up).
    #[serde(default = "crate::core::schema::none_option")]
    pub unseen_turns: Option<u64>,
    /// Live foreground process name (`foreground.name`).
    #[serde(default = "crate::core::schema::none_option")]
    pub foreground_cmd: Option<String>,
    /// Spawning parent terminal/pane identifier (`parent`).
    #[serde(default = "crate::core::schema::none_option")]
    pub parent_pane_id: Option<String>,
    /// `true` when status came directly from OSC 7501 reporting.
    #[serde(default = "crate::core::schema::none_option")]
    pub osc7501_reported: Option<bool>,
    /// Terminal multiplexer backend owning this pane (`"hc"`, `"herdr"`, `"rex"`).
    #[serde(default = "crate::core::schema::none_option")]
    pub backend: Option<String>,
    /// TCP listening ports inside this terminal (Rex `com.superlogical.terminal.ports`, bounded to 16).
    #[serde(default = "crate::core::schema::empty_vec")]
    pub listening_ports: Vec<u16>,
    /// Redacted program name from OSC 7577 Program Resume (e.g. `"claude"`, `"nvim"`).
    #[serde(default = "crate::core::schema::none_option")]
    pub resume_program: Option<String>,
    /// Total active OSC 7501 records (root + hierarchical child `id` tasks).
    #[serde(default = "crate::core::schema::none_option")]
    pub status_records_count: Option<u16>,
}

/// Canonical lookup key for [`HerdrPaneMeta`] in [`crate::core::CockpitSnapshot::pane_meta`].
#[must_use]
pub fn pane_meta_key(machine: &str, pane_id: &str) -> String {
    format!("{machine}\0{pane_id}")
}

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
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
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ApiTokenView {
    pub token_id: String,
    pub label: String,
    pub owner: String,
    pub role: String,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub allowed_repos: Vec<String>,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub created_ms: u64,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub expires_ms: u64,
    #[serde(default = "crate::core::schema::none_option")]
    pub revoked_at_ms: Option<u64>,
}

/// Candidate-bound contributor pull-request approval view.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PrApprovalView {
    pub approval_id: String,
    pub repository: String,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub pull_request_number: u64,
    pub candidate_id: String,
    pub revision: String,
    pub author: String,
    pub status: String,
    #[serde(default = "crate::core::schema::none_option")]
    pub decided_by: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub reason: Option<String>,
}
