//! Claim metadata, Slurm/HC forms, cockpit snapshot, watch frames, and remote Egglog proof witness.

/// Side-map metadata for an active fleet claim parsed from `/v1/claims` or `/v1/snapshot`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ClaimItemMeta {
    #[serde(default = "crate::core::schema::none_option")]
    pub expires_ms: Option<u64>,
    #[serde(default = "crate::core::schema::none_option")]
    pub session: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub tool: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub host: Option<String>,
}

/// Editable form state for the inline `SUBMIT BATCH JOB` Slurm panel.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlurmSubmitForm {
    pub partition: String,
    pub cpus: String,
    pub mem_mb: String,
    pub gpus: String,
    pub time_min: String,
    pub command: String,
}

impl Default for SlurmSubmitForm {
    fn default() -> Self {
        Self {
            partition: String::new(),
            cpus: crate::core::DEFAULT_SLURM_CPUS.to_string(),
            mem_mb: crate::core::DEFAULT_SLURM_MEM_MB.to_string(),
            gpus: crate::core::DEFAULT_SLURM_GPUS.to_string(),
            time_min: crate::core::DEFAULT_SLURM_TIME_MIN.to_string(),
            command: String::new(),
        }
    }
}

/// Editable form state and last wave receipt for the View 5 `SLURM AGENT DAG` launcher.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlurmCairnDagForm {
    pub repository: String,
    pub root_change_id: Option<String>,
    pub agent_kind: String,
    pub partition: String,
    pub cpus: String,
    pub dry_run: bool,
    pub last_wave: Option<kiln_fleet_core::wire_types::SlurmCairnDagLaunchResponse>,
}

impl Default for SlurmCairnDagForm {
    fn default() -> Self {
        Self {
            repository: String::new(),
            root_change_id: None,
            agent_kind: crate::core::DEFAULT_SLURM_CAIRN_DAG_AGENT.to_owned(),
            partition: crate::core::DEFAULT_SLURM_CAIRN_DAG_PARTITION.to_owned(),
            cpus: crate::core::DEFAULT_SLURM_CAIRN_DAG_CPUS.to_string(),
            dry_run: false,
            last_wave: None,
        }
    }
}

/// Editable form state for the inline View 2 `+ CONNECT HC` per-user registration form.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HcConnectionRegisterForm {
    pub label: String,
    pub socket_path: String,
    pub herdr_machine: String,
    pub machine: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CockpitSnapshot {
    pub machines: Vec<crate::core::MachineRow>,
    pub claims: Vec<crate::core::ClaimRow>,
    #[serde(default = "crate::core::schema::empty_map")]
    pub claim_meta: std::collections::BTreeMap<String, ClaimItemMeta>,
    pub work: Vec<crate::core::WorkRow>,
    #[serde(default = "crate::core::schema::empty_map")]
    pub work_meta: std::collections::BTreeMap<String, crate::core::WorkItemMeta>,
    #[serde(default = "crate::core::schema::empty_work_queue_summary")]
    pub work_summary: crate::core::WorkQueueSummary,
    pub attempts: Vec<crate::core::AttemptRow>,
    pub panes: Vec<crate::core::PaneRow>,
    #[serde(default = "crate::core::schema::empty_map")]
    pub pane_meta: std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
    pub dispatch_state: String,
    pub error: Option<String>,
    pub observed_at_ms: u64,
    pub head_rv: u64,
    pub finalizers: Vec<crate::core::FinalizerRow>,
    #[serde(default = "crate::core::schema::empty_map")]
    pub finalizer_pending_keys: std::collections::BTreeMap<String, Vec<String>>,
    pub reconcile_plan: Option<crate::core::ReconcilePlanSummary>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub tokens: Vec<crate::core::ApiTokenView>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub approvals: Vec<crate::core::PrApprovalView>,
    #[serde(default = "crate::core::schema::none_option")]
    pub merge_train: Option<crate::core::MergeTrainStatusView>,
    #[serde(default = "crate::core::schema::none_option")]
    pub workload_identity: Option<crate::core::WorkloadIdentityView>,
    #[serde(default = "crate::core::schema::none_option")]
    pub mantle_status: Option<crate::core::MantleStatusSnapshot>,
    #[serde(default = "crate::core::schema::none_option")]
    pub fleet_pulse: Option<crate::core::FleetPulseSnapshot>,
    #[serde(default = "crate::core::schema::none_option")]
    pub rising_tide_matrix: Option<crate::core::RisingTideMatrixSnapshot>,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub builders_online: usize,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub builders_total: usize,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub last_heartbeat_ms: u64,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub projects: Vec<super::nexus::ProjectRecordView>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub cairn_changes: Vec<super::nexus::CairnChangeSummaryView>,
    #[serde(default = "crate::core::schema::none_option")]
    pub whoami: Option<kiln_fleet_core::wire_types::CallerWhoamiDto>,
    #[serde(default = "crate::core::schema::none_option")]
    pub fairness: Option<kiln_fleet_core::wire_types::FairnessStatusDto>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub presence: Vec<kiln_fleet_core::wire_types::PresenceEntryDto>,
    #[serde(default = "crate::core::schema::none_option")]
    pub slurm_status: Option<kiln_fleet_core::wire_types::SlurmClusterStatusDto>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub hc_connections: Vec<kiln_fleet_core::wire_types::HcConnectionProfileDto>,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub hc_connections_rv: u64,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub decisions: Vec<crate::core::upgrade::FleetDecisionRow>,
}

impl CockpitSnapshot {
    /// Looks up live [`crate::core::HostPulseSummary`] for `machine_name` when
    /// [`Self::fleet_pulse`] is present.
    #[must_use]
    pub fn host_pulse(&self, machine_name: &str) -> Option<&crate::core::HostPulseSummary> {
        self.fleet_pulse
            .as_ref()
            .and_then(|pulse| pulse.host_pulse(machine_name))
    }
}

/// One typed watch delta frame parsed from `GET /v1/watch?since=<rv>`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WatchEventFrame {
    pub rv: u64,
    pub kind: String,
    pub resource: String,
    pub key: String,
    #[serde(default = "crate::core::schema::none_option")]
    pub payload_json: Option<String>,
}

/// Parsed response from `GET /v1/watch?since=<rv>`, preserving `Bookmark` `rv`
/// cursors, incremental `payload_json` deltas, and `410 Gone` (`resync_required`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WatchPollBatch {
    pub head_rv: u64,
    pub bookmark_rv: u64,
    pub events: Vec<WatchEventFrame>,
    pub resync_required: bool,
}

/// Outcome of applying a [`WatchPollBatch`] incrementally to [`CockpitSnapshot`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeltaApplyOutcome {
    /// Every event (and any `Bookmark` cursor update) was applied in-place;
    /// callers advance `last_rv` to `cursor_rv` without re-fetching `/v1/snapshot`.
    Applied {
        cursor_rv: u64,
        deltas_applied: usize,
        bookmark_updated: bool,
    },
    /// Watch cursor expired (`410 Gone`), regressed, or an event requires a full
    /// `/v1/snapshot` reload. Snapshot state is left untouched.
    FullResyncRequired { reason: String },
}

/// Maximum active entries permitted in a merge train (`kiln_review_core::merge_train::MAX_TRAIN_ENTRIES`).
pub const MAX_MERGE_TRAIN_ENTRIES: usize = 128;
/// Maximum dynamic user `hc` connections (`kiln_fleet::config::MAX_USER_HC_CONNECTIONS`).
pub const MAX_USER_HC_CONNECTIONS: usize = 64;
/// Maximum byte length for remote Egglog proof payloads (64 KiB).
pub const MAX_EGGLOG_PAYLOAD_BYTES: usize = 64 * 1_024;

/// Sealed proof-carrying witness for a remote `/api/verify/egglog` proof request.
///
/// The inner `payload` is private and constructible only via
/// [`prove_egglog_remote_proof`], preventing View 08 or `client::verify_egglog`
/// from firing doomed POSTs against local `/v1` fleet endpoints or empty payloads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedEgglogRemoteProof {
    payload: String,
}

impl VerifiedEgglogRemoteProof {
    /// Borrow the verified Egglog JSON payload.
    #[must_use]
    pub fn payload(&self) -> &str {
        &self.payload
    }
}

/// Prove that a remote `/api/verify/egglog` proof request is supported and non-empty.
pub fn prove_egglog_remote_proof(
    base_url: &str,
    payload: &str,
    inflight: bool,
) -> Result<VerifiedEgglogRemoteProof, kiln_fleet_core::action_witnesses::ActionBlock> {
    if crate::core::api_prefix(base_url) == "/v1" {
        return Err(kiln_fleet_core::action_witnesses::ActionBlock::EndpointUnsupported);
    }
    if inflight {
        return Err(
            kiln_fleet_core::action_witnesses::ActionBlock::InvalidInput {
                field: "egglog",
                detail: "remote proof request already in flight".to_owned(),
            },
        );
    }
    if payload.trim().is_empty() {
        return Err(
            kiln_fleet_core::action_witnesses::ActionBlock::InvalidInput {
                field: "payload",
                detail: "Egglog payload must not be empty".to_owned(),
            },
        );
    }
    if payload.len() > MAX_EGGLOG_PAYLOAD_BYTES {
        return Err(
            kiln_fleet_core::action_witnesses::ActionBlock::InvalidInput {
                field: "payload",
                detail: format!("Egglog payload exceeds {MAX_EGGLOG_PAYLOAD_BYTES} bytes"),
            },
        );
    }
    Ok(VerifiedEgglogRemoteProof {
        payload: payload.to_owned(),
    })
}
