//! Pure functional core for the live Aspen-backed Rising-Tide Fleet Capability Matrix.
//!
//! Zero I/O, zero `iced` coupling. Deserializes and fail-closes both:
//! - `onixos.fleet-capability-report.v1` (`onix conformance --fleet-capability-report --receipts-dir ... --json`)
//! - `aspen.rising-tide.matrix.v1` (`molten rising-tide matrix --json`)
//!
//! Enforces strict anti-substitution and fail-closed invariants:
//! - Empty or blank `non_claims` are rejected fail-closed (both explicit empty
//!   arrays and verified/stale evidence lacking explicit non-claims).
//! - Unknown schemas, unknown cell statuses, missing columns, duplicate repos,
//!   and malformed BLAKE3 digests fail closed.
//! - `not_applicable` is tracked separately and NEVER counted as `verified` or `failed`.
//! - `promotion_ready` is `true` ONLY when `total_rows > 0`, `verified_cells > 0`,
//!   `stale_cells == 0`, `not_recorded_cells == 0`, and `failed_cells == 0`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Canonical schema identifier for `onix conformance --fleet-capability-report --json`.
pub const ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1: &str = "onixos.fleet-capability-report.v1";

/// Canonical schema identifier for `molten rising-tide matrix --json`.
pub const ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1: &str = "aspen.rising-tide.matrix.v1";

/// Canonical schema identifier for individual Rising-Tide evidence receipts.
pub const RISING_TIDE_EVIDENCE_SCHEMA_V1: &str = "onixos.rising-tide-evidence.v1";

/// Live HTTP endpoint for Rising-Tide matrix snapshots when served by Kiln/Aspen.
pub const RISING_TIDE_MATRIX_ROUTE: &str = "/api/rising-tide/matrix";

/// SSE event name carrying a live Rising-Tide matrix snapshot frame.
pub const SSE_EVENT_RISING_TIDE_MATRIX: &str = "rising_tide_matrix";

/// Canonical 9-repository fleet order for the Rising-Tide capability matrix.
pub const CANONICAL_FLEET_REPOS: [&str; 9] = [
    "OnixOS",
    "Mantle",
    "Aspen",
    "Kiln",
    "Noble",
    "ChaosControl",
    "Tile",
    "Onix-Mesh",
    "Onix-Darwin",
];

/// Hard upper bound on matrix rows retained in memory.
pub const MAX_MATRIX_ROWS: usize = 32;

/// Hard upper bound on non-claim statements retained per scope.
pub const MAX_NON_CLAIMS: usize = 32;

/// Hard upper bound on anti-substitution rules retained per matrix.
pub const MAX_ANTI_SUBSTITUTION_RULES: usize = 16;

/// Hard upper bound on BLAKE3 receipt references retained per repository row.
pub const MAX_RECEIPT_REFS_PER_ROW: usize = 16;

/// Hard upper bound on ChaosControl replay digests retained per repository row.
pub const MAX_REPLAY_DIGESTS_PER_ROW: usize = 16;

/// Hard upper bound on host names retained per repository row.
pub const MAX_HOSTS_PER_ROW: usize = 16;

/// Expected lowercase hex length of a BLAKE3 / SHA-256 digest.
const DIGEST_HEX_LEN: usize = 64;

/// Milliseconds per second for converting Aspen `evaluated_at_unix_secs`.
const MS_PER_SEC: u64 = 1_000;

/// Stable error codes returned on fail-closed Rising-Tide matrix load rejection.
pub const E_RT_MATRIX_INVALID_JSON: &str = "E_RT_MATRIX_INVALID_JSON";
pub const E_RT_MATRIX_UNSUPPORTED_SCHEMA: &str = "E_RT_MATRIX_UNSUPPORTED_SCHEMA";
pub const E_RT_MATRIX_EMPTY_NON_CLAIMS: &str = "E_RT_MATRIX_EMPTY_NON_CLAIMS";
pub const E_RT_MATRIX_EMPTY_ROWS: &str = "E_RT_MATRIX_EMPTY_ROWS";
pub const E_RT_MATRIX_ROW_LIMIT_EXCEEDED: &str = "E_RT_MATRIX_ROW_LIMIT_EXCEEDED";
pub const E_RT_MATRIX_EMPTY_REPO: &str = "E_RT_MATRIX_EMPTY_REPO";
pub const E_RT_MATRIX_DUPLICATE_REPO: &str = "E_RT_MATRIX_DUPLICATE_REPO";
pub const E_RT_MATRIX_MISSING_COLUMN: &str = "E_RT_MATRIX_MISSING_COLUMN";
pub const E_RT_MATRIX_INVALID_CELL_STATUS: &str = "E_RT_MATRIX_INVALID_CELL_STATUS";
pub const E_RT_MATRIX_INVALID_DIGEST: &str = "E_RT_MATRIX_INVALID_DIGEST";

/// Provenance source schema for a loaded [`RisingTideMatrixSnapshot`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RisingTideMatrixSource {
    OnixosFleetCapabilityReport,
    AspenRisingTideMatrix,
}

impl RisingTideMatrixSource {
    /// Canonical wire schema identifier for this matrix source.
    #[must_use]
    pub const fn schema_id(self) -> &'static str {
        match self {
            Self::OnixosFleetCapabilityReport => ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            Self::AspenRisingTideMatrix => ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1,
        }
    }

    /// Operator-facing source badge label.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::OnixosFleetCapabilityReport => "ONIXOS REPORT",
            Self::AspenRisingTideMatrix => "ASPEN LIVE",
        }
    }
}

/// Column layout family carried by a [`RisingTideMatrixSnapshot`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RisingTideColumnSchema {
    /// OnixOS capability columns: `code_wired`, `unit_verified`, `chaoscontrol_vm_verified`,
    /// `live_x86_64_verified`, `live_aarch64_verified`, `cross_host_verified`.
    #[default]
    OnixosCapability,
    /// Aspen world-state provenance columns: `loopback_unit`, `cassette_replay`,
    /// `deterministic_chaos_control_vm`, `fresh_physical_host`, `cross_host_live`, `world_promotion`.
    AspenProvenance,
}

const fn default_column_schema() -> RisingTideColumnSchema {
    RisingTideColumnSchema::OnixosCapability
}

/// The 6 canonical column slots in the Rising-Tide fleet capability matrix.
#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RisingTideColumn {
    CodeWired,
    UnitVerified,
    ChaosControlVmVerified,
    LiveX86_64Verified,
    LiveAarch64Verified,
    CrossHostVerified,
}

impl RisingTideColumn {
    /// All 6 column slots in canonical left-to-right display order.
    pub const ALL: [Self; 6] = [
        Self::CodeWired,
        Self::UnitVerified,
        Self::ChaosControlVmVerified,
        Self::LiveX86_64Verified,
        Self::LiveAarch64Verified,
        Self::CrossHostVerified,
    ];

    /// OnixOS snake_case JSON key for this slot.
    #[must_use]
    pub const fn onixos_wire_key(self) -> &'static str {
        match self {
            Self::CodeWired => "code_wired",
            Self::UnitVerified => "unit_verified",
            Self::ChaosControlVmVerified => "chaoscontrol_vm_verified",
            Self::LiveX86_64Verified => "live_x86_64_verified",
            Self::LiveAarch64Verified => "live_aarch64_verified",
            Self::CrossHostVerified => "cross_host_verified",
        }
    }

    /// Aspen native `MatrixColumn` snake_case JSON key for this slot.
    #[must_use]
    pub const fn aspen_wire_key(self) -> &'static str {
        match self {
            Self::CodeWired => "loopback_unit",
            Self::UnitVerified => "cassette_replay",
            Self::ChaosControlVmVerified => "deterministic_chaos_control_vm",
            Self::LiveX86_64Verified => "fresh_physical_host",
            Self::LiveAarch64Verified => "cross_host_live",
            Self::CrossHostVerified => "world_promotion",
        }
    }

    /// Compact ASCII table header token for the given [`RisingTideColumnSchema`].
    #[must_use]
    pub const fn short_label_for(self, layout: RisingTideColumnSchema) -> &'static str {
        match layout {
            RisingTideColumnSchema::OnixosCapability => match self {
                Self::CodeWired => "WIRED",
                Self::UnitVerified => "UNIT",
                Self::ChaosControlVmVerified => "CC-VM",
                Self::LiveX86_64Verified => "X86_64",
                Self::LiveAarch64Verified => "AARCH64",
                Self::CrossHostVerified => "X-HOST",
            },
            RisingTideColumnSchema::AspenProvenance => match self {
                Self::CodeWired => "UNIT",
                Self::UnitVerified => "CASS",
                Self::ChaosControlVmVerified => "CC-VM",
                Self::LiveX86_64Verified => "HOST",
                Self::LiveAarch64Verified => "X-HOST",
                Self::CrossHostVerified => "PROMO",
            },
        }
    }
}

/// Honest verification status for one cell of the Rising-Tide capability matrix.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RisingTideCellStatus {
    Verified,
    Stale,
    NotRecorded,
    NotApplicable,
    Failed,
}

impl RisingTideCellStatus {
    /// Canonical snake_case wire token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Stale => "stale",
            Self::NotRecorded => "not_recorded",
            Self::NotApplicable => "not_applicable",
            Self::Failed => "failed",
        }
    }

    /// Strict wire parser with zero silent fallbacks.
    pub fn parse_wire(raw: &str) -> Option<Self> {
        match raw.trim() {
            "verified" => Some(Self::Verified),
            "stale" => Some(Self::Stale),
            "not_recorded" => Some(Self::NotRecorded),
            "not_applicable" => Some(Self::NotApplicable),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    /// Full operator-facing badge label.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Verified => "VERIFIED",
            Self::Stale => "STALE",
            Self::NotRecorded => "NOT REC",
            Self::NotApplicable => "N/A",
            Self::Failed => "FAILED",
        }
    }

    /// Dense single-cell badge label for the 6-column table view.
    #[must_use]
    pub const fn compact_badge_label(self) -> &'static str {
        match self {
            Self::Verified => "VER",
            Self::Stale => "STALE",
            Self::NotRecorded => "--",
            Self::NotApplicable => "N/A",
            Self::Failed => "FAIL",
        }
    }

    /// Semantic signal tone for cockpit badge rendering.
    ///
    /// - `Verified` -> `Success` (green)
    /// - `Stale` -> `Warning` (amber)
    /// - `NotRecorded` -> `Queued` (muted neutral)
    /// - `NotApplicable` -> `Info` (cool slate-blue, visually distinct from both `Verified` and `Failed`)
    /// - `Failed` -> `Danger` (crimson)
    #[must_use]
    pub const fn signal_tone(self) -> crate::core::SignalTone {
        match self {
            Self::Verified => crate::core::SignalTone::Success,
            Self::Stale => crate::core::SignalTone::Warning,
            Self::NotRecorded => crate::core::SignalTone::Queued,
            Self::NotApplicable => crate::core::SignalTone::Info,
            Self::Failed => crate::core::SignalTone::Danger,
        }
    }

    /// Returns `true` when this cell blocks fleet promotion readiness.
    ///
    /// `NotApplicable` is explicitly neither `Verified` nor `Failed` and does
    /// not block promotion (for example, Linux KVM ChaosControl on Apple Silicon
    /// `Onix-Darwin`).
    #[must_use]
    pub const fn blocks_promotion(self) -> bool {
        match self {
            Self::Verified | Self::NotApplicable => false,
            Self::Stale | Self::NotRecorded | Self::Failed => true,
        }
    }
}

impl fmt::Display for RisingTideCellStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for RisingTideCellStatus {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for RisingTideCellStatus {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CellStatusVisitor;
        impl serde::de::Visitor<'_> for CellStatusVisitor {
            type Value = RisingTideCellStatus;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "one of \"verified\", \"stale\", \"not_recorded\", \"not_applicable\", \"failed\"",
                )
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                RisingTideCellStatus::parse_wire(value).ok_or_else(|| {
                    E::unknown_variant(
                        value,
                        &[
                            "verified",
                            "stale",
                            "not_recorded",
                            "not_applicable",
                            "failed",
                        ],
                    )
                })
            }
        }
        deserializer.deserialize_str(CellStatusVisitor)
    }
}

/// Optional per-cell provenance evidence extracted from structured cell objects.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RisingTideCellEvidence {
    #[serde(default = "crate::core::schema::empty_vec")]
    pub receipt_refs: Vec<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub chaoscontrol_replay_digest: Option<String>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub hosts: Vec<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub stale_reason: Option<String>,
}

/// One repository row in the Rising-Tide fleet capability matrix.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RisingTideMatrixRow {
    pub repo: String,
    pub code_wired: RisingTideCellStatus,
    pub unit_verified: RisingTideCellStatus,
    pub chaoscontrol_vm_verified: RisingTideCellStatus,
    pub live_x86_64_verified: RisingTideCellStatus,
    pub live_aarch64_verified: RisingTideCellStatus,
    pub cross_host_verified: RisingTideCellStatus,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub receipt_refs: Vec<String>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub chaoscontrol_replay_digests: Vec<String>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub hosts: Vec<String>,
    #[serde(default = "crate::core::schema::empty_map")]
    pub cell_evidence: BTreeMap<RisingTideColumn, RisingTideCellEvidence>,
    #[serde(default = "crate::core::schema::none_option")]
    pub repo_rev: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub observed_at_ms: Option<u64>,
    #[serde(default = "crate::core::schema::none_option")]
    pub stale_reason: Option<String>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub non_claims: Vec<String>,
}

impl RisingTideMatrixRow {
    /// Returns the verification status of a specific column slot on this row.
    #[must_use]
    pub const fn cell_status(&self, column: RisingTideColumn) -> RisingTideCellStatus {
        match column {
            RisingTideColumn::CodeWired => self.code_wired,
            RisingTideColumn::UnitVerified => self.unit_verified,
            RisingTideColumn::ChaosControlVmVerified => self.chaoscontrol_vm_verified,
            RisingTideColumn::LiveX86_64Verified => self.live_x86_64_verified,
            RisingTideColumn::LiveAarch64Verified => self.live_aarch64_verified,
            RisingTideColumn::CrossHostVerified => self.cross_host_verified,
        }
    }

    /// Returns all 6 `(column, status)` pairs in canonical display order.
    #[must_use]
    pub const fn cells(&self) -> [(RisingTideColumn, RisingTideCellStatus); 6] {
        [
            (RisingTideColumn::CodeWired, self.code_wired),
            (RisingTideColumn::UnitVerified, self.unit_verified),
            (
                RisingTideColumn::ChaosControlVmVerified,
                self.chaoscontrol_vm_verified,
            ),
            (
                RisingTideColumn::LiveX86_64Verified,
                self.live_x86_64_verified,
            ),
            (
                RisingTideColumn::LiveAarch64Verified,
                self.live_aarch64_verified,
            ),
            (
                RisingTideColumn::CrossHostVerified,
                self.cross_host_verified,
            ),
        ]
    }

    /// Returns `true` if any cell in this row is `Stale`.
    #[must_use]
    pub fn has_stale(&self) -> bool {
        self.cells()
            .into_iter()
            .any(|(_, status)| status == RisingTideCellStatus::Stale)
    }

    /// Returns `true` if any cell in this row is `Failed`.
    #[must_use]
    pub fn has_failed(&self) -> bool {
        self.cells()
            .into_iter()
            .any(|(_, status)| status == RisingTideCellStatus::Failed)
    }

    /// Returns `true` if this row has at least one `Verified` cell and no cell blocking promotion.
    #[must_use]
    pub fn is_promotion_ready(&self) -> bool {
        let mut any_verified = false;
        for (_, status) in self.cells() {
            if status == RisingTideCellStatus::Verified {
                any_verified = true;
            }
            if status.blocks_promotion() {
                return false;
            }
        }
        any_verified
    }

    /// Formats a tooltip/detail text summary for this row's BLAKE3 receipts and replay digests.
    #[must_use]
    pub fn format_receipt_tooltip(&self) -> String {
        let mut lines = Vec::new();
        lines.push(format!("REPO: {}", self.repo));
        if let Some(rev) = &self.repo_rev {
            lines.push(format!("REV: {rev}"));
        }
        if !self.hosts.is_empty() {
            lines.push(format!("HOSTS: {}", self.hosts.join(", ")));
        }
        if self.receipt_refs.is_empty() {
            lines.push("RECEIPTS: none recorded".to_owned());
        } else {
            for (idx, digest) in self.receipt_refs.iter().enumerate() {
                lines.push(format!("RECEIPT[{}]: {digest}", idx.saturating_add(1)));
            }
        }
        if !self.chaoscontrol_replay_digests.is_empty() {
            for (idx, digest) in self.chaoscontrol_replay_digests.iter().enumerate() {
                lines.push(format!("CC-REPLAY[{}]: {digest}", idx.saturating_add(1)));
            }
        }
        if let Some(reason) = &self.stale_reason {
            lines.push(format!("STALE: {reason}"));
        }
        lines.join("\n")
    }

    /// Truncates variable-length vectors to strict collection bounds.
    pub fn enforce_bounds(&mut self) {
        self.receipt_refs.truncate(MAX_RECEIPT_REFS_PER_ROW);
        self.chaoscontrol_replay_digests
            .truncate(MAX_REPLAY_DIGESTS_PER_ROW);
        self.hosts.truncate(MAX_HOSTS_PER_ROW);
        self.non_claims.truncate(MAX_NON_CLAIMS);
    }
}

/// Summary badge counters computed deterministically over a [`RisingTideMatrixSnapshot`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RisingTideMatrixSummary {
    pub total_rows: usize,
    pub total_cells: usize,
    pub verified_cells: usize,
    pub stale_cells: usize,
    pub not_recorded_cells: usize,
    pub not_applicable_cells: usize,
    pub failed_cells: usize,
    pub promotion_ready: bool,
}

/// Pure deterministic summary computation for a slice of [`RisingTideMatrixRow`]s.
///
/// Invariants:
/// - `not_applicable_cells` is counted separately and NEVER merged into `verified_cells` or `failed_cells`.
/// - `promotion_ready` is `true` iff `total_rows > 0`, `verified_cells > 0`,
///   `stale_cells == 0`, `not_recorded_cells == 0`, and `failed_cells == 0`.
#[must_use]
pub fn compute_matrix_summary(rows: &[RisingTideMatrixRow]) -> RisingTideMatrixSummary {
    let mut verified_cells = 0usize;
    let mut stale_cells = 0usize;
    let mut not_recorded_cells = 0usize;
    let mut not_applicable_cells = 0usize;
    let mut failed_cells = 0usize;

    for row in rows {
        for (_, status) in row.cells() {
            match status {
                RisingTideCellStatus::Verified => {
                    verified_cells = verified_cells.saturating_add(1);
                }
                RisingTideCellStatus::Stale => {
                    stale_cells = stale_cells.saturating_add(1);
                }
                RisingTideCellStatus::NotRecorded => {
                    not_recorded_cells = not_recorded_cells.saturating_add(1);
                }
                RisingTideCellStatus::NotApplicable => {
                    not_applicable_cells = not_applicable_cells.saturating_add(1);
                }
                RisingTideCellStatus::Failed => {
                    failed_cells = failed_cells.saturating_add(1);
                }
            }
        }
    }

    let total_rows = rows.len();
    let total_cells = total_rows.saturating_mul(RisingTideColumn::ALL.len());
    let promotion_ready = total_rows > 0
        && verified_cells > 0
        && stale_cells == 0
        && not_recorded_cells == 0
        && failed_cells == 0;

    RisingTideMatrixSummary {
        total_rows,
        total_cells,
        verified_cells,
        stale_cells,
        not_recorded_cells,
        not_applicable_cells,
        failed_cells,
        promotion_ready,
    }
}

/// Validated, fail-closed Rising-Tide Fleet Capability Matrix snapshot.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RisingTideMatrixSnapshot {
    pub schema: String,
    pub source: RisingTideMatrixSource,
    #[serde(default = "default_column_schema")]
    pub column_schema: RisingTideColumnSchema,
    #[serde(default = "crate::core::schema::none_option")]
    pub evidence_schema: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub world_state_digest: Option<String>,
    #[serde(default = "crate::core::schema::none_option")]
    pub observed_at_ms: Option<u64>,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub rejected_receipts_count: usize,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub anti_substitution_rules: Vec<String>,
    pub rows: Vec<RisingTideMatrixRow>,
    pub non_claims: Vec<String>,
    pub summary: RisingTideMatrixSummary,
}

impl RisingTideMatrixSnapshot {
    /// Number of `verified` cells across the matrix.
    #[must_use]
    pub const fn verified_cells(&self) -> usize {
        self.summary.verified_cells
    }

    /// Number of `stale` cells across the matrix.
    #[must_use]
    pub const fn stale_cells(&self) -> usize {
        self.summary.stale_cells
    }

    /// Number of `not_recorded` cells across the matrix.
    #[must_use]
    pub const fn not_recorded_cells(&self) -> usize {
        self.summary.not_recorded_cells
    }

    /// Number of `not_applicable` cells across the matrix.
    #[must_use]
    pub const fn not_applicable_cells(&self) -> usize {
        self.summary.not_applicable_cells
    }

    /// Number of `failed` cells across the matrix.
    #[must_use]
    pub const fn failed_cells(&self) -> usize {
        self.summary.failed_cells
    }

    /// Whether the entire fleet matrix satisfies fail-closed promotion readiness.
    #[must_use]
    pub const fn promotion_ready(&self) -> bool {
        self.summary.promotion_ready
    }

    /// Enforces collection ceilings and recomputes summary counters deterministically.
    pub fn enforce_bounds(&mut self) {
        self.anti_substitution_rules
            .truncate(MAX_ANTI_SUBSTITUTION_RULES);
        self.non_claims.truncate(MAX_NON_CLAIMS);
        self.rows.truncate(MAX_MATRIX_ROWS);
        for row in &mut self.rows {
            row.enforce_bounds();
        }
        let recomputed = compute_matrix_summary(&self.rows);
        self.summary = RisingTideMatrixSummary {
            promotion_ready: recomputed.promotion_ready && self.summary.promotion_ready,
            ..recomputed
        };
    }
}

/// Fail-closed validation error returned when loading a Rising-Tide matrix snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RisingTideMatrixError {
    InvalidJson(String),
    UnsupportedSchema(String),
    EmptyNonClaims {
        scope: String,
    },
    EmptyRows,
    RowLimitExceeded {
        count: usize,
        max: usize,
    },
    EmptyRepoName {
        row_index: usize,
    },
    DuplicateRepo {
        repo: String,
    },
    MissingColumn {
        repo: String,
        column: &'static str,
    },
    InvalidCellStatus {
        repo: String,
        column: &'static str,
        raw: String,
    },
    InvalidDigest {
        field: String,
        value: String,
    },
}

impl RisingTideMatrixError {
    /// Stable machine-readable error code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidJson(_) => E_RT_MATRIX_INVALID_JSON,
            Self::UnsupportedSchema(_) => E_RT_MATRIX_UNSUPPORTED_SCHEMA,
            Self::EmptyNonClaims { .. } => E_RT_MATRIX_EMPTY_NON_CLAIMS,
            Self::EmptyRows => E_RT_MATRIX_EMPTY_ROWS,
            Self::RowLimitExceeded { .. } => E_RT_MATRIX_ROW_LIMIT_EXCEEDED,
            Self::EmptyRepoName { .. } => E_RT_MATRIX_EMPTY_REPO,
            Self::DuplicateRepo { .. } => E_RT_MATRIX_DUPLICATE_REPO,
            Self::MissingColumn { .. } => E_RT_MATRIX_MISSING_COLUMN,
            Self::InvalidCellStatus { .. } => E_RT_MATRIX_INVALID_CELL_STATUS,
            Self::InvalidDigest { .. } => E_RT_MATRIX_INVALID_DIGEST,
        }
    }
}

impl fmt::Display for RisingTideMatrixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson(detail) => write!(f, "{}: {detail}", self.code()),
            Self::UnsupportedSchema(schema) => write!(
                f,
                "{}: unsupported schema {schema:?}; expected {ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1:?} or {ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1:?}",
                self.code()
            ),
            Self::EmptyNonClaims { scope } => write!(
                f,
                "{}: {scope} must carry at least one non-empty non_claims entry",
                self.code()
            ),
            Self::EmptyRows => write!(f, "{}: matrix rows must not be empty", self.code()),
            Self::RowLimitExceeded { count, max } => {
                write!(f, "{}: row count {count} exceeds max {max}", self.code())
            }
            Self::EmptyRepoName { row_index } => {
                write!(f, "{}: row {row_index} has an empty repo name", self.code())
            }
            Self::DuplicateRepo { repo } => {
                write!(f, "{}: duplicate repo row {repo:?}", self.code())
            }
            Self::MissingColumn { repo, column } => write!(
                f,
                "{}: row {repo:?} missing required column {column:?}",
                self.code()
            ),
            Self::InvalidCellStatus { repo, column, raw } => write!(
                f,
                "{}: row {repo:?} column {column:?} has invalid status {raw:?}",
                self.code()
            ),
            Self::InvalidDigest { field, value } => write!(
                f,
                "{}: field {field:?} has invalid BLAKE3 digest {value:?}",
                self.code()
            ),
        }
    }
}

impl std::error::Error for RisingTideMatrixError {}

/// Validates a lowercase 64-hex BLAKE3 digest with optional `blake3:` or `b3:` prefix.
#[must_use]
pub fn is_valid_blake3_ref(raw: &str) -> bool {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("blake3:")
        .or_else(|| trimmed.strip_prefix("b3:"))
        .unwrap_or(trimmed);
    hex.len() == DIGEST_HEX_LEN
        && hex
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Abbreviates a BLAKE3 receipt reference or replay digest for compact cockpit chips.
#[must_use]
pub fn abbreviate_digest(raw: &str, max_hex_chars: usize) -> String {
    let trimmed = raw.trim();
    let (prefix, hex) = if let Some(rest) = trimmed.strip_prefix("blake3:") {
        ("b3:", rest)
    } else if let Some(rest) = trimmed.strip_prefix("b3:") {
        ("b3:", rest)
    } else {
        ("b3:", trimmed)
    };
    let take_len = max_hex_chars.max(4);
    let short: String = hex.chars().take(take_len).collect();
    if hex.chars().count() > take_len {
        format!("{prefix}{short}…")
    } else {
        format!("{prefix}{short}")
    }
}

/// Parse and validate a Rising-Tide matrix JSON string (`onixos.fleet-capability-report.v1`
/// or `aspen.rising-tide.matrix.v1`).
pub fn parse_rising_tide_matrix_str(
    raw: &str,
) -> Result<RisingTideMatrixSnapshot, RisingTideMatrixError> {
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|err| RisingTideMatrixError::InvalidJson(err.to_string()))?;
    parse_rising_tide_matrix_json(&value)
}

/// Parse and fail-close validate a [`serde_json::Value`] into a [`RisingTideMatrixSnapshot`].
pub fn parse_rising_tide_matrix_json(
    value: &serde_json::Value,
) -> Result<RisingTideMatrixSnapshot, RisingTideMatrixError> {
    let Some(obj) = value.as_object() else {
        return Err(RisingTideMatrixError::InvalidJson(
            "root value must be a JSON object".to_owned(),
        ));
    };

    let schema = obj
        .get("schema")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let source = match schema {
        ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1 => {
            RisingTideMatrixSource::OnixosFleetCapabilityReport
        }
        ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1 => RisingTideMatrixSource::AspenRisingTideMatrix,
        other => {
            return Err(RisingTideMatrixError::UnsupportedSchema(other.to_owned()));
        }
    };

    // Detect whether rows use Aspen's native 6 provenance columns or OnixOS's 6 capability columns.
    let column_schema = detect_column_schema(source, obj);

    // Top-level `non_claims`: mandatory for OnixOS; for Aspen, validated strictly when present
    // and aggregated fail-closed from row/cell non-claims when omitted.
    let top_level_non_claims = match obj.get("non_claims") {
        Some(raw_nc) => Some(parse_required_non_claims(Some(raw_nc), "matrix")?),
        None => match source {
            RisingTideMatrixSource::OnixosFleetCapabilityReport => {
                return Err(RisingTideMatrixError::EmptyNonClaims {
                    scope: "matrix".to_owned(),
                });
            }
            RisingTideMatrixSource::AspenRisingTideMatrix => None,
        },
    };

    let evidence_schema = clean_optional_string(obj.get("evidence_schema"));
    let world_state_digest = parse_optional_digest(
        obj.get("world_state_digest")
            .or_else(|| obj.get("aspen_world_state_digest")),
        "world_state_digest",
    )?;
    let observed_at_ms = obj
        .get("observed_at_ms")
        .or_else(|| obj.get("generated_at_ms"))
        .and_then(serde_json::Value::as_u64)
        .or_else(|| {
            obj.get("evaluated_at_unix_secs")
                .and_then(serde_json::Value::as_u64)
                .map(|secs| secs.saturating_mul(MS_PER_SEC))
        });
    let rejected_receipts_count = obj
        .get("rejected_receipts")
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);

    let anti_substitution_rules = obj
        .get("anti_substitution_rules")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(crate::core::schema::clean_inline_text)
                .filter(|s| !s.is_empty())
                .take(MAX_ANTI_SUBSTITUTION_RULES)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let Some(raw_rows) = obj.get("rows").and_then(serde_json::Value::as_array) else {
        return Err(RisingTideMatrixError::EmptyRows);
    };
    if raw_rows.is_empty() {
        return Err(RisingTideMatrixError::EmptyRows);
    }
    if raw_rows.len() > MAX_MATRIX_ROWS {
        return Err(RisingTideMatrixError::RowLimitExceeded {
            count: raw_rows.len(),
            max: MAX_MATRIX_ROWS,
        });
    }

    let has_top_level_non_claims = top_level_non_claims.is_some();
    let mut seen_repos = BTreeSet::new();
    let mut rows = Vec::with_capacity(raw_rows.len());
    let mut aggregated_non_claims = top_level_non_claims.unwrap_or_default();
    for (row_index, raw_row) in raw_rows.iter().enumerate() {
        let row = parse_matrix_row(
            raw_row,
            row_index,
            source,
            column_schema,
            has_top_level_non_claims,
        )?;
        let normalized_repo = row.repo.to_ascii_lowercase();
        if !seen_repos.insert(normalized_repo) {
            return Err(RisingTideMatrixError::DuplicateRepo { repo: row.repo });
        }
        if !has_top_level_non_claims {
            for nc in &row.non_claims {
                push_unique_bounded(&mut aggregated_non_claims, nc, MAX_NON_CLAIMS);
            }
        }
        rows.push(row);
    }

    // Fail-closed: a loaded matrix must ALWAYS carry explicit non-empty `non_claims`.
    if aggregated_non_claims.is_empty() {
        return Err(RisingTideMatrixError::EmptyNonClaims {
            scope: "matrix".to_owned(),
        });
    }

    let mut summary = compute_matrix_summary(&rows);
    // Fail-closed: an explicit `"promotion_ready": false` from upstream can downgrade
    // readiness to `false`, while an upstream `true` can NEVER override failing/stale/missing cells.
    let declared_promotion_ready = obj
        .get("promotion_ready")
        .or_else(|| value.pointer("/summary/promotion_ready"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    summary.promotion_ready = summary.promotion_ready && declared_promotion_ready;

    Ok(RisingTideMatrixSnapshot {
        schema: schema.to_owned(),
        source,
        column_schema,
        evidence_schema,
        world_state_digest,
        observed_at_ms,
        rejected_receipts_count,
        anti_substitution_rules,
        rows,
        non_claims: aggregated_non_claims,
        summary,
    })
}

fn detect_column_schema(
    source: RisingTideMatrixSource,
    root: &serde_json::Map<String, serde_json::Value>,
) -> RisingTideColumnSchema {
    if source == RisingTideMatrixSource::OnixosFleetCapabilityReport {
        return RisingTideColumnSchema::OnixosCapability;
    }
    if let Some(cols) = root.get("columns").and_then(serde_json::Value::as_array)
        && cols
            .iter()
            .filter_map(serde_json::Value::as_str)
            .any(|c| c == "loopback_unit" || c == "world_promotion")
    {
        return RisingTideColumnSchema::AspenProvenance;
    }
    if let Some(first_row) = root
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| rows.first())
        .and_then(serde_json::Value::as_object)
    {
        let has_aspen_flat = first_row.contains_key("loopback_unit");
        let has_aspen_nested = first_row
            .get("cells")
            .and_then(serde_json::Value::as_object)
            .is_some_and(|cells| cells.contains_key("loopback_unit"));
        if has_aspen_flat || has_aspen_nested {
            return RisingTideColumnSchema::AspenProvenance;
        }
    }
    RisingTideColumnSchema::OnixosCapability
}

fn parse_matrix_row(
    raw_row: &serde_json::Value,
    row_index: usize,
    source: RisingTideMatrixSource,
    column_schema: RisingTideColumnSchema,
    has_top_level_non_claims: bool,
) -> Result<RisingTideMatrixRow, RisingTideMatrixError> {
    let Some(obj) = raw_row.as_object() else {
        return Err(RisingTideMatrixError::InvalidJson(format!(
            "row {row_index} must be a JSON object"
        )));
    };

    let repo = obj
        .get("repo")
        .and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .unwrap_or_default();
    if repo.is_empty() {
        return Err(RisingTideMatrixError::EmptyRepoName { row_index });
    }

    let nested_cells = obj.get("cells").and_then(serde_json::Value::as_object);
    let mut receipt_refs = Vec::new();
    let mut replay_digests = Vec::new();
    let mut hosts = Vec::new();
    let mut cell_evidence = BTreeMap::new();
    let mut collected_cell_non_claims = Vec::new();
    let mut inferred_stale_reason: Option<String> = None;
    let mut active_cell_missing_non_claims: Option<&'static str> = None;

    let mut statuses = [RisingTideCellStatus::NotRecorded; 6];
    for (idx, col) in RisingTideColumn::ALL.into_iter().enumerate() {
        let wire_key = match column_schema {
            RisingTideColumnSchema::OnixosCapability => col.onixos_wire_key(),
            RisingTideColumnSchema::AspenProvenance => col.aspen_wire_key(),
        };
        let cell_val = obj
            .get(wire_key)
            .or_else(|| nested_cells.and_then(|map| map.get(wire_key)));
        let Some(raw_cell) = cell_val else {
            return Err(RisingTideMatrixError::MissingColumn {
                repo,
                column: wire_key,
            });
        };
        let parsed_cell = parse_cell_value(&repo, wire_key, raw_cell)?;
        if let Some(slot) = statuses.get_mut(idx) {
            *slot = parsed_cell.status;
        }
        if matches!(
            parsed_cell.status,
            RisingTideCellStatus::Verified | RisingTideCellStatus::Stale
        ) && parsed_cell.non_claims.is_empty()
            && active_cell_missing_non_claims.is_none()
        {
            active_cell_missing_non_claims = Some(wire_key);
        }
        for digest in &parsed_cell.evidence.receipt_refs {
            push_unique_bounded(&mut receipt_refs, digest, MAX_RECEIPT_REFS_PER_ROW);
        }
        if let Some(digest) = parsed_cell.evidence.chaoscontrol_replay_digest.as_ref() {
            push_unique_bounded(&mut replay_digests, digest, MAX_REPLAY_DIGESTS_PER_ROW);
        }
        for host in &parsed_cell.evidence.hosts {
            push_unique_bounded(&mut hosts, host, MAX_HOSTS_PER_ROW);
        }
        if inferred_stale_reason.is_none()
            && parsed_cell.status == RisingTideCellStatus::Stale
            && let Some(reason) = parsed_cell.evidence.stale_reason.clone()
        {
            inferred_stale_reason = Some(reason);
        }
        if !parsed_cell.evidence.receipt_refs.is_empty()
            || parsed_cell.evidence.chaoscontrol_replay_digest.is_some()
            || !parsed_cell.evidence.hosts.is_empty()
            || parsed_cell.evidence.stale_reason.is_some()
        {
            cell_evidence.insert(col, parsed_cell.evidence);
        }
        for nc in parsed_cell.non_claims {
            push_unique_bounded(&mut collected_cell_non_claims, &nc, MAX_NON_CLAIMS);
        }
    }

    // Collect row-level BLAKE3 receipt refs & ChaosControl replay digests.
    collect_digest_list(
        obj.get("receipt_refs")
            .or_else(|| obj.get("receipt_blake3_refs")),
        &format!("{repo}.receipt_refs"),
        &mut receipt_refs,
        MAX_RECEIPT_REFS_PER_ROW,
    )?;
    for key in ["receipt_blake3", "receipt_ref", "executing_bin_blake3"] {
        if let Some(digest) = parse_optional_digest(obj.get(key), &format!("{repo}.{key}"))? {
            push_unique_bounded(&mut receipt_refs, &digest, MAX_RECEIPT_REFS_PER_ROW);
        }
    }

    collect_digest_list(
        obj.get("chaoscontrol_replay_digests"),
        &format!("{repo}.chaoscontrol_replay_digests"),
        &mut replay_digests,
        MAX_REPLAY_DIGESTS_PER_ROW,
    )?;
    for key in [
        "chaoscontrol_replay_digest",
        "replay_digest",
        "replay_digest_blake3",
    ] {
        if let Some(digest) = parse_optional_digest(obj.get(key), &format!("{repo}.{key}"))? {
            push_unique_bounded(&mut replay_digests, &digest, MAX_REPLAY_DIGESTS_PER_ROW);
        }
    }
    collect_structured_receipts(
        obj.get("receipts"),
        &repo,
        &mut receipt_refs,
        &mut replay_digests,
    )?;

    let row_non_claims = match obj.get("non_claims") {
        Some(raw_nc) => parse_required_non_claims(Some(raw_nc), &format!("row {repo}"))?,
        None => match source {
            RisingTideMatrixSource::OnixosFleetCapabilityReport => {
                return Err(RisingTideMatrixError::EmptyNonClaims {
                    scope: format!("row {repo}"),
                });
            }
            RisingTideMatrixSource::AspenRisingTideMatrix => {
                // In native Aspen `FleetCapabilityMatrix`, `non_claims` live per-cell;
                // every `verified`/`stale` cell must carry non-empty `non_claims` unless
                // covered by explicit row/top-level `non_claims`.
                if let Some(col_key) = active_cell_missing_non_claims
                    && !has_top_level_non_claims
                {
                    return Err(RisingTideMatrixError::EmptyNonClaims {
                        scope: format!("{repo}.{col_key}"),
                    });
                }
                collected_cell_non_claims
            }
        },
    };

    let repo_rev = clean_optional_string(
        obj.get("repo_rev")
            .or_else(|| obj.get("expected_git_rev"))
            .or_else(|| obj.get("git_rev")),
    );
    let observed_at_ms = obj
        .get("observed_at_ms")
        .and_then(serde_json::Value::as_u64);
    let stale_reason = clean_optional_string(obj.get("stale_reason")).or(inferred_stale_reason);

    let [
        code_wired,
        unit_verified,
        chaoscontrol_vm_verified,
        live_x86_64_verified,
        live_aarch64_verified,
        cross_host_verified,
    ] = statuses;

    Ok(RisingTideMatrixRow {
        repo,
        code_wired,
        unit_verified,
        chaoscontrol_vm_verified,
        live_x86_64_verified,
        live_aarch64_verified,
        cross_host_verified,
        receipt_refs,
        chaoscontrol_replay_digests: replay_digests,
        hosts,
        cell_evidence,
        repo_rev,
        observed_at_ms,
        stale_reason,
        non_claims: row_non_claims,
    })
}

struct ParsedCell {
    status: RisingTideCellStatus,
    evidence: RisingTideCellEvidence,
    non_claims: Vec<String>,
}

fn parse_cell_value(
    repo: &str,
    wire_key: &'static str,
    raw_cell: &serde_json::Value,
) -> Result<ParsedCell, RisingTideMatrixError> {
    if let Some(status_str) = raw_cell.as_str() {
        let Some(status) = RisingTideCellStatus::parse_wire(status_str) else {
            return Err(RisingTideMatrixError::InvalidCellStatus {
                repo: repo.to_owned(),
                column: wire_key,
                raw: status_str.to_owned(),
            });
        };
        return Ok(ParsedCell {
            status,
            evidence: RisingTideCellEvidence::default(),
            non_claims: Vec::new(),
        });
    }

    let Some(cell_obj) = raw_cell.as_object() else {
        return Err(RisingTideMatrixError::InvalidCellStatus {
            repo: repo.to_owned(),
            column: wire_key,
            raw: raw_cell.to_string(),
        });
    };

    let status_str = cell_obj
        .get("state")
        .or_else(|| cell_obj.get("status"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let Some(status) = RisingTideCellStatus::parse_wire(status_str) else {
        return Err(RisingTideMatrixError::InvalidCellStatus {
            repo: repo.to_owned(),
            column: wire_key,
            raw: status_str.to_owned(),
        });
    };

    let field_prefix = format!("{repo}.{wire_key}");
    let mut receipt_refs = Vec::new();
    collect_digest_list(
        cell_obj
            .get("receipt_blake3_refs")
            .or_else(|| cell_obj.get("receipt_refs")),
        &format!("{field_prefix}.receipt_blake3_refs"),
        &mut receipt_refs,
        MAX_RECEIPT_REFS_PER_ROW,
    )?;
    if let Some(single_ref) = parse_optional_digest(
        cell_obj
            .get("receipt_ref")
            .or_else(|| cell_obj.get("receipt_blake3"))
            .or_else(|| cell_obj.get("executing_bin_blake3"))
            .or_else(|| cell_obj.get("blake3")),
        &format!("{field_prefix}.receipt_ref"),
    )? {
        push_unique_bounded(&mut receipt_refs, &single_ref, MAX_RECEIPT_REFS_PER_ROW);
    }

    let chaoscontrol_replay_digest = parse_optional_digest(
        cell_obj
            .get("chaoscontrol_replay_digest")
            .or_else(|| cell_obj.get("replay_digest_blake3"))
            .or_else(|| cell_obj.get("replay_digest")),
        &format!("{field_prefix}.chaoscontrol_replay_digest"),
    )?;

    let hosts = cell_obj
        .get("hosts")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(crate::core::schema::clean_inline_text)
                .filter(|s| !s.is_empty())
                .take(MAX_HOSTS_PER_ROW)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let stale_reason = clean_optional_string(cell_obj.get("stale_reason")).or_else(|| {
        cell_obj
            .get("stale_reasons")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(crate::core::schema::clean_inline_text)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .filter(|joined| !joined.is_empty())
    });

    // Reject blank strings inside cell `non_claims`; allow empty array ONLY on `NotRecorded`/`NotApplicable`.
    let non_claims = match cell_obj.get("non_claims") {
        Some(raw_nc) => {
            let parsed = parse_non_claims_array(raw_nc, &field_prefix)?;
            if parsed.is_empty()
                && matches!(
                    status,
                    RisingTideCellStatus::Verified | RisingTideCellStatus::Stale
                )
            {
                return Err(RisingTideMatrixError::EmptyNonClaims {
                    scope: field_prefix,
                });
            }
            parsed
        }
        None => Vec::new(),
    };

    Ok(ParsedCell {
        status,
        evidence: RisingTideCellEvidence {
            receipt_refs,
            chaoscontrol_replay_digest,
            hosts,
            stale_reason,
        },
        non_claims,
    })
}

fn parse_non_claims_array(
    raw: &serde_json::Value,
    scope: &str,
) -> Result<Vec<String>, RisingTideMatrixError> {
    let Some(items) = raw.as_array() else {
        return Err(RisingTideMatrixError::EmptyNonClaims {
            scope: scope.to_owned(),
        });
    };
    let mut out = Vec::with_capacity(items.len().min(MAX_NON_CLAIMS));
    for item in items {
        let Some(text) = item.as_str() else {
            return Err(RisingTideMatrixError::EmptyNonClaims {
                scope: scope.to_owned(),
            });
        };
        let cleaned = crate::core::schema::clean_inline_text(text);
        if cleaned.is_empty() {
            return Err(RisingTideMatrixError::EmptyNonClaims {
                scope: scope.to_owned(),
            });
        }
        if out.len() < MAX_NON_CLAIMS {
            out.push(cleaned);
        }
    }
    Ok(out)
}

fn parse_required_non_claims(
    raw: Option<&serde_json::Value>,
    scope: &str,
) -> Result<Vec<String>, RisingTideMatrixError> {
    let Some(val) = raw else {
        return Err(RisingTideMatrixError::EmptyNonClaims {
            scope: scope.to_owned(),
        });
    };
    let out = parse_non_claims_array(val, scope)?;
    if out.is_empty() {
        return Err(RisingTideMatrixError::EmptyNonClaims {
            scope: scope.to_owned(),
        });
    }
    Ok(out)
}

fn parse_optional_digest(
    raw: Option<&serde_json::Value>,
    field: &str,
) -> Result<Option<String>, RisingTideMatrixError> {
    let Some(val) = raw else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(None);
    }
    let Some(text) = val.as_str() else {
        return Err(RisingTideMatrixError::InvalidDigest {
            field: field.to_owned(),
            value: val.to_string(),
        });
    };
    let trimmed = text.trim();
    if !is_valid_blake3_ref(trimmed) {
        return Err(RisingTideMatrixError::InvalidDigest {
            field: field.to_owned(),
            value: trimmed.to_owned(),
        });
    }
    Ok(Some(trimmed.to_owned()))
}

fn collect_digest_list(
    raw: Option<&serde_json::Value>,
    field: &str,
    target: &mut Vec<String>,
    cap: usize,
) -> Result<(), RisingTideMatrixError> {
    let Some(val) = raw else {
        return Ok(());
    };
    if val.is_null() {
        return Ok(());
    }
    let Some(items) = val.as_array() else {
        return Err(RisingTideMatrixError::InvalidDigest {
            field: field.to_owned(),
            value: val.to_string(),
        });
    };
    for item in items {
        let Some(text) = item.as_str() else {
            return Err(RisingTideMatrixError::InvalidDigest {
                field: field.to_owned(),
                value: item.to_string(),
            });
        };
        let trimmed = text.trim();
        if !is_valid_blake3_ref(trimmed) {
            return Err(RisingTideMatrixError::InvalidDigest {
                field: field.to_owned(),
                value: trimmed.to_owned(),
            });
        }
        push_unique_bounded(target, trimmed, cap);
    }
    Ok(())
}

fn collect_structured_receipts(
    raw: Option<&serde_json::Value>,
    repo: &str,
    receipt_refs: &mut Vec<String>,
    replay_digests: &mut Vec<String>,
) -> Result<(), RisingTideMatrixError> {
    let Some(val) = raw else {
        return Ok(());
    };
    if val.is_null() {
        return Ok(());
    }
    let Some(items) = val.as_array() else {
        return Err(RisingTideMatrixError::InvalidJson(format!(
            "{repo}.receipts must be an array"
        )));
    };
    for (idx, item) in items.iter().enumerate() {
        if let Some(raw_ref) = item.as_str() {
            let trimmed = raw_ref.trim();
            if !is_valid_blake3_ref(trimmed) {
                return Err(RisingTideMatrixError::InvalidDigest {
                    field: format!("{repo}.receipts[{idx}]"),
                    value: trimmed.to_owned(),
                });
            }
            push_unique_bounded(receipt_refs, trimmed, MAX_RECEIPT_REFS_PER_ROW);
            continue;
        }
        let Some(rec_obj) = item.as_object() else {
            return Err(RisingTideMatrixError::InvalidJson(format!(
                "{repo}.receipts[{idx}] must be a digest string or receipt object"
            )));
        };
        if let Some(digest) = parse_optional_digest(
            rec_obj
                .get("receipt_ref")
                .or_else(|| rec_obj.get("receipt_blake3"))
                .or_else(|| rec_obj.get("executing_bin_blake3"))
                .or_else(|| rec_obj.get("blake3")),
            &format!("{repo}.receipts[{idx}].blake3"),
        )? {
            push_unique_bounded(receipt_refs, &digest, MAX_RECEIPT_REFS_PER_ROW);
        }
        if let Some(digest) = parse_optional_digest(
            rec_obj
                .get("chaoscontrol_replay_digest")
                .or_else(|| rec_obj.get("replay_digest_blake3"))
                .or_else(|| rec_obj.get("replay_digest")),
            &format!("{repo}.receipts[{idx}].chaoscontrol_replay_digest"),
        )? {
            push_unique_bounded(replay_digests, &digest, MAX_REPLAY_DIGESTS_PER_ROW);
        }
    }
    Ok(())
}

fn clean_optional_string(raw: Option<&serde_json::Value>) -> Option<String> {
    raw.and_then(serde_json::Value::as_str)
        .map(crate::core::schema::clean_inline_text)
        .filter(|s| !s.is_empty())
}

fn push_unique_bounded(target: &mut Vec<String>, candidate: &str, cap: usize) {
    if target.len() < cap && !target.iter().any(|existing| existing == candidate) {
        target.push(candidate.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const DIGEST_B: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    const DIGEST_C: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn sample_onixos_report_json() -> serde_json::Value {
        serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "evidence_schema": RISING_TIDE_EVIDENCE_SCHEMA_V1,
            "anti_substitution_rules": [
                "loopback_unit-cannot-substitute-for-deterministic_chaoscontrol_vm-or-fresh_physical_host",
                "verify_kvm-false-hosts-must-emit-not-applicable-never-pass"
            ],
            "receipts_evaluated": 2,
            "rejected_receipts": [],
            "rows": [
                {
                    "repo": "OnixOS",
                    "code_wired": "verified",
                    "unit_verified": "verified",
                    "chaoscontrol_vm_verified": "verified",
                    "live_x86_64_verified": "stale",
                    "live_aarch64_verified": "not_recorded",
                    "cross_host_verified": "not_recorded",
                    "receipt_refs": [format!("blake3:{DIGEST_A}")],
                    "chaoscontrol_replay_digests": [DIGEST_B],
                    "repo_rev": "82f3ec91",
                    "stale_reason": "live x86_64 receipt rev 219a4cc6 older than HEAD 82f3ec91",
                    "non_claims": ["unit-tests-do-not-prove-hardware-boot-blessing"]
                },
                {
                    "repo": "ChaosControl",
                    "code_wired": "verified",
                    "unit_verified": "verified",
                    "chaoscontrol_vm_verified": "verified",
                    "live_x86_64_verified": "not_recorded",
                    "live_aarch64_verified": "not_applicable",
                    "cross_host_verified": "not_recorded",
                    "receipt_refs": [DIGEST_A],
                    "chaoscontrol_replay_digests": [DIGEST_B],
                    "non_claims": ["chaoscontrol-kvm-vmm-is-linux-x86_64-kvm-only"]
                },
                {
                    "repo": "Onix-Darwin",
                    "code_wired": "verified",
                    "unit_verified": "not_recorded",
                    "chaoscontrol_vm_verified": "not_applicable",
                    "live_x86_64_verified": "not_applicable",
                    "live_aarch64_verified": "not_recorded",
                    "cross_host_verified": "not_recorded",
                    "non_claims": ["apple-silicon-darwin-hosts-have-verify-kvm-false"]
                }
            ],
            "non_claims": [
                "not_recorded-cells-require-bound-rising-tide-receipts-matching-their-exact-provenance-class"
            ]
        })
    }

    fn sample_aspen_native_matrix_json() -> serde_json::Value {
        let mut rows = Vec::with_capacity(CANONICAL_FLEET_REPOS.len());
        for repo in CANONICAL_FLEET_REPOS {
            let (cc_state, host_state, xhost_state, promo_state) = match repo {
                "ChaosControl" => ("verified", "verified", "verified", "verified"),
                "Tile" => ("not_applicable", "verified", "not_applicable", "verified"),
                "Onix-Darwin" => ("not_applicable", "verified", "verified", "verified"),
                _ => ("verified", "verified", "verified", "verified"),
            };
            let cell = |state: &str, with_replay: bool| {
                let mut map = serde_json::Map::new();
                map.insert(
                    "state".to_owned(),
                    serde_json::Value::String(state.to_owned()),
                );
                map.insert(
                    "receipt_blake3_refs".to_owned(),
                    if state == "verified" {
                        serde_json::json!([DIGEST_A])
                    } else {
                        serde_json::json!([])
                    },
                );
                map.insert(
                    "hosts".to_owned(),
                    if state == "verified" {
                        serde_json::json!(["britton-desktop"])
                    } else {
                        serde_json::json!([])
                    },
                );
                map.insert(
                    "non_claims".to_owned(),
                    if state == "verified" || state == "stale" {
                        serde_json::json!([format!("{repo}-{state}-bounded-scope")])
                    } else {
                        serde_json::json!([])
                    },
                );
                map.insert("stale_reasons".to_owned(), serde_json::json!([]));
                if with_replay && state == "verified" {
                    map.insert(
                        "replay_digest_blake3".to_owned(),
                        serde_json::Value::String(DIGEST_B.to_owned()),
                    );
                }
                serde_json::Value::Object(map)
            };
            rows.push(serde_json::json!({
                "repo": repo,
                "expected_git_rev": "ba34236e6",
                "cells": {
                    "loopback_unit": cell("verified", false),
                    "cassette_replay": cell("verified", false),
                    "deterministic_chaos_control_vm": cell(cc_state, true),
                    "fresh_physical_host": cell(host_state, false),
                    "cross_host_live": cell(xhost_state, false),
                    "world_promotion": cell(promo_state, false),
                }
            }));
        }
        serde_json::json!({
            "schema": ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1,
            "evaluated_at_unix_secs": 1_766_250_000u64,
            "columns": [
                "loopback_unit",
                "cassette_replay",
                "deterministic_chaos_control_vm",
                "fresh_physical_host",
                "cross_host_live",
                "world_promotion"
            ],
            "rows": rows,
            "rejected_receipts": [],
            "unmapped_receipt_blake3s": []
        })
    }

    #[test]
    fn parses_onixos_fleet_capability_report_with_stale_and_not_applicable() -> Result<(), String> {
        let matrix = parse_rising_tide_matrix_json(&sample_onixos_report_json())
            .map_err(|err| err.to_string())?;
        assert_eq!(
            matrix.source,
            RisingTideMatrixSource::OnixosFleetCapabilityReport
        );
        assert_eq!(
            matrix.column_schema,
            RisingTideColumnSchema::OnixosCapability
        );
        assert_eq!(matrix.schema, ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1);
        assert_eq!(matrix.rows.len(), 3);
        assert_eq!(matrix.verified_cells(), 7);
        assert_eq!(matrix.stale_cells(), 1);
        assert_eq!(matrix.not_recorded_cells(), 7);
        assert_eq!(matrix.not_applicable_cells(), 3);
        assert_eq!(matrix.failed_cells(), 0);
        assert!(!matrix.promotion_ready());

        let Some(onixos) = matrix.rows.first() else {
            return Err("missing OnixOS row".to_owned());
        };
        assert_eq!(onixos.repo, "OnixOS");
        assert!(onixos.has_stale());
        assert!(!onixos.has_failed());
        assert_eq!(onixos.receipt_refs, vec![format!("blake3:{DIGEST_A}")]);
        assert_eq!(
            onixos.chaoscontrol_replay_digests,
            vec![DIGEST_B.to_owned()]
        );
        assert!(
            onixos
                .format_receipt_tooltip()
                .contains(&format!("blake3:{DIGEST_A}"))
        );
        assert!(onixos.format_receipt_tooltip().contains(DIGEST_B));
        Ok(())
    }

    #[test]
    fn parses_native_aspen_nine_repo_matrix_and_computes_promotion_ready() -> Result<(), String> {
        let matrix = parse_rising_tide_matrix_json(&sample_aspen_native_matrix_json())
            .map_err(|err| err.to_string())?;
        assert_eq!(matrix.source, RisingTideMatrixSource::AspenRisingTideMatrix);
        assert_eq!(
            matrix.column_schema,
            RisingTideColumnSchema::AspenProvenance
        );
        assert_eq!(matrix.schema, ASPEN_RISING_TIDE_MATRIX_SCHEMA_V1);
        assert_eq!(matrix.observed_at_ms, Some(1_766_250_000_000));
        assert_eq!(matrix.rows.len(), 9);
        // 9 repos x 6 columns = 54 total cells; 3 are not_applicable (Tile:2, Onix-Darwin:1)
        assert_eq!(matrix.summary.total_cells, 54);
        assert_eq!(matrix.verified_cells(), 51);
        assert_eq!(matrix.not_applicable_cells(), 3);
        assert_eq!(matrix.stale_cells(), 0);
        assert_eq!(matrix.not_recorded_cells(), 0);
        assert_eq!(matrix.failed_cells(), 0);
        assert!(matrix.promotion_ready());
        assert!(!matrix.non_claims.is_empty());

        let Some(darwin) = matrix.rows.iter().find(|r| r.repo == "Onix-Darwin") else {
            return Err("missing Onix-Darwin row".to_owned());
        };
        assert_eq!(
            darwin.chaoscontrol_vm_verified,
            RisingTideCellStatus::NotApplicable
        );
        assert_eq!(darwin.repo_rev.as_deref(), Some("ba34236e6"));
        assert_eq!(darwin.hosts, vec!["britton-desktop".to_owned()]);
        assert!(darwin.is_promotion_ready());
        Ok(())
    }

    #[test]
    fn stale_cell_degrades_promotion_ready_to_false_even_if_upstream_claims_true()
    -> Result<(), String> {
        let mut payload = sample_aspen_native_matrix_json();
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("promotion_ready".to_owned(), serde_json::Value::Bool(true));
        }
        if let Some(cell) = payload.pointer_mut("/rows/0/cells/deterministic_chaos_control_vm")
            && let Some(cell_obj) = cell.as_object_mut()
        {
            cell_obj.insert(
                "state".to_owned(),
                serde_json::Value::String("stale".to_owned()),
            );
            cell_obj.insert(
                "stale_reasons".to_owned(),
                serde_json::json!(["ttl expired at 1766249000"]),
            );
        }
        let matrix = parse_rising_tide_matrix_json(&payload).map_err(|err| err.to_string())?;
        assert_eq!(matrix.stale_cells(), 1);
        assert_eq!(matrix.verified_cells(), 50);
        assert!(!matrix.promotion_ready());
        let Some(onixos) = matrix.rows.first() else {
            return Err("missing OnixOS row".to_owned());
        };
        assert_eq!(
            onixos.stale_reason.as_deref(),
            Some("ttl expired at 1766249000")
        );
        Ok(())
    }

    #[test]
    fn not_applicable_is_never_counted_as_verified_or_failed_and_all_na_is_not_promotion_ready()
    -> Result<(), String> {
        let payload = serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [{
                "repo": "Onix-Darwin",
                "code_wired": "not_applicable",
                "unit_verified": "not_applicable",
                "chaoscontrol_vm_verified": "not_applicable",
                "live_x86_64_verified": "not_applicable",
                "live_aarch64_verified": "not_applicable",
                "cross_host_verified": "not_applicable",
                "non_claims": ["all-na-fixture-proves-zero-execution"]
            }],
            "non_claims": ["all-na-matrix-cannot-claim-promotion-ready"]
        });
        let matrix = parse_rising_tide_matrix_json(&payload).map_err(|err| err.to_string())?;
        assert_eq!(matrix.verified_cells(), 0);
        assert_eq!(matrix.failed_cells(), 0);
        assert_eq!(matrix.stale_cells(), 0);
        assert_eq!(matrix.not_recorded_cells(), 0);
        assert_eq!(matrix.not_applicable_cells(), 6);
        assert!(!matrix.promotion_ready());
        Ok(())
    }

    #[test]
    fn rejects_empty_or_blank_non_claims_fail_closed() {
        let mut top_empty = sample_onixos_report_json();
        if let Some(obj) = top_empty.as_object_mut() {
            obj.insert("non_claims".to_owned(), serde_json::json!([]));
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&top_empty)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_EMPTY_NON_CLAIMS)
        );

        let mut top_blank = sample_onixos_report_json();
        if let Some(obj) = top_blank.as_object_mut() {
            obj.insert("non_claims".to_owned(), serde_json::json!(["   "]));
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&top_blank)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_EMPTY_NON_CLAIMS)
        );

        let mut row_empty = sample_onixos_report_json();
        if let Some(nc) = row_empty.pointer_mut("/rows/0/non_claims") {
            *nc = serde_json::json!([]);
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&row_empty)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_EMPTY_NON_CLAIMS)
        );

        // Verified cell in native Aspen matrix with empty `non_claims` must also fail closed.
        let mut aspen_empty_cell_nc = sample_aspen_native_matrix_json();
        if let Some(nc) = aspen_empty_cell_nc.pointer_mut("/rows/0/cells/loopback_unit/non_claims")
        {
            *nc = serde_json::json!([]);
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&aspen_empty_cell_nc)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_EMPTY_NON_CLAIMS)
        );
    }

    #[test]
    fn rejects_unknown_schema_invalid_status_and_bad_blake3_digest() {
        let mut bad_schema = sample_onixos_report_json();
        if let Some(obj) = bad_schema.as_object_mut() {
            obj.insert(
                "schema".to_owned(),
                serde_json::Value::String("aspen.rising-tide.matrix.v99".to_owned()),
            );
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&bad_schema)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_UNSUPPORTED_SCHEMA)
        );

        let mut bad_status = sample_onixos_report_json();
        if let Some(cell) = bad_status.pointer_mut("/rows/0/code_wired") {
            *cell = serde_json::Value::String("probably_ok".to_owned());
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&bad_status)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_INVALID_CELL_STATUS)
        );

        let mut bad_digest = sample_onixos_report_json();
        if let Some(refs) = bad_digest.pointer_mut("/rows/0/receipt_refs") {
            *refs = serde_json::json!(["not-a-valid-blake3-digest"]);
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&bad_digest)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_INVALID_DIGEST)
        );

        // World-state digest validation on Aspen schema
        let mut bad_world = sample_aspen_native_matrix_json();
        if let Some(obj) = bad_world.as_object_mut() {
            obj.insert(
                "world_state_digest".to_owned(),
                serde_json::Value::String(format!("blake3:{DIGEST_C}extra")),
            );
        }
        assert_eq!(
            parse_rising_tide_matrix_json(&bad_world)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_INVALID_DIGEST)
        );
    }

    #[test]
    fn parse_str_roundtrips_json_and_handles_invalid_json() -> Result<(), String> {
        let raw =
            serde_json::to_string(&sample_onixos_report_json()).map_err(|err| err.to_string())?;
        let parsed = parse_rising_tide_matrix_str(&raw).map_err(|err| err.to_string())?;
        assert_eq!(parsed.rows.len(), 3);
        assert_eq!(
            parse_rising_tide_matrix_str("{not valid json")
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_INVALID_JSON)
        );
        Ok(())
    }

    #[test]
    fn extracts_structured_receipts_and_rejects_structural_violations() -> Result<(), String> {
        let with_receipts = serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [{
                "repo": "OnixOS",
                "code_wired": "verified",
                "unit_verified": "verified",
                "chaoscontrol_vm_verified": "verified",
                "live_x86_64_verified": "verified",
                "live_aarch64_verified": "verified",
                "cross_host_verified": "verified",
                "receipts": [{
                    "executing_bin_blake3": DIGEST_A,
                    "chaoscontrol_replay_digest": DIGEST_B
                }],
                "non_claims": ["structured-receipt-scope-bounded"]
            }],
            "non_claims": ["structured-report-non-claim"]
        });
        let parsed =
            parse_rising_tide_matrix_json(&with_receipts).map_err(|err| err.to_string())?;
        assert!(parsed.promotion_ready());
        let Some(row) = parsed.rows.first() else {
            return Err("missing OnixOS row".to_owned());
        };
        assert_eq!(row.receipt_refs, vec![DIGEST_A.to_owned()]);
        assert_eq!(row.chaoscontrol_replay_digests, vec![DIGEST_B.to_owned()]);

        // Empty rows rejected
        let empty_rows = serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [],
            "non_claims": ["matrix-nc"]
        });
        assert_eq!(
            parse_rising_tide_matrix_json(&empty_rows)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_EMPTY_ROWS)
        );

        // Duplicate repo rejected (case-insensitive)
        let dup_repo = serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [
                {
                    "repo": "OnixOS",
                    "code_wired": "verified",
                    "unit_verified": "verified",
                    "chaoscontrol_vm_verified": "not_recorded",
                    "live_x86_64_verified": "not_recorded",
                    "live_aarch64_verified": "not_recorded",
                    "cross_host_verified": "not_recorded",
                    "non_claims": ["nc-1"]
                },
                {
                    "repo": "onixos",
                    "code_wired": "verified",
                    "unit_verified": "verified",
                    "chaoscontrol_vm_verified": "not_recorded",
                    "live_x86_64_verified": "not_recorded",
                    "live_aarch64_verified": "not_recorded",
                    "cross_host_verified": "not_recorded",
                    "non_claims": ["nc-2"]
                }
            ],
            "non_claims": ["matrix-nc"]
        });
        assert_eq!(
            parse_rising_tide_matrix_json(&dup_repo)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_DUPLICATE_REPO)
        );

        // Missing required column rejected
        let missing_col = serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [{
                "repo": "OnixOS",
                "code_wired": "verified",
                "unit_verified": "verified",
                "non_claims": ["nc-1"]
            }],
            "non_claims": ["matrix-nc"]
        });
        assert_eq!(
            parse_rising_tide_matrix_json(&missing_col)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_MISSING_COLUMN)
        );

        // Empty repo name rejected
        let empty_repo = serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [{
                "repo": "   ",
                "code_wired": "verified",
                "unit_verified": "verified",
                "chaoscontrol_vm_verified": "not_recorded",
                "live_x86_64_verified": "not_recorded",
                "live_aarch64_verified": "not_recorded",
                "cross_host_verified": "not_recorded",
                "non_claims": ["nc-1"]
            }],
            "non_claims": ["matrix-nc"]
        });
        assert_eq!(
            parse_rising_tide_matrix_json(&empty_repo)
                .err()
                .map(|e| e.code()),
            Some(E_RT_MATRIX_EMPTY_REPO)
        );

        // Failed cell blocks promotion_ready
        let failed_cell = serde_json::json!({
            "schema": ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [{
                "repo": "Kiln",
                "code_wired": "verified",
                "unit_verified": "verified",
                "chaoscontrol_vm_verified": "failed",
                "live_x86_64_verified": "verified",
                "live_aarch64_verified": "verified",
                "cross_host_verified": "verified",
                "non_claims": ["failed-vm-campaign"]
            }],
            "non_claims": ["matrix-nc"]
        });
        let failed_matrix =
            parse_rising_tide_matrix_json(&failed_cell).map_err(|err| err.to_string())?;
        assert_eq!(failed_matrix.failed_cells(), 1);
        assert_eq!(failed_matrix.verified_cells(), 5);
        assert!(!failed_matrix.promotion_ready());

        // Upstream `promotion_ready: false` downgrades readiness fail-closed
        let mut upstream_false = with_receipts;
        if let Some(obj) = upstream_false.as_object_mut() {
            obj.insert("promotion_ready".to_owned(), serde_json::Value::Bool(false));
        }
        let downgraded =
            parse_rising_tide_matrix_json(&upstream_false).map_err(|err| err.to_string())?;
        assert_eq!(downgraded.verified_cells(), 6);
        assert!(!downgraded.promotion_ready());
        Ok(())
    }
}
