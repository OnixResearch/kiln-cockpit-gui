//! Pure Mantle Executor telemetry projection (`kiln.mantle-status.v1`) for `GET /api/mantle/status`.

/// Canonical wire schema identifier for `GET /api/mantle/status`.
pub const MANTLE_STATUS_SCHEMA_V1: &str = "kiln.mantle-status.v1";

/// Maximum recent builds retained in [`MantleStatusSnapshot::recent_builds`].
pub const MAX_RECENT_BUILDS: usize = 16;

/// Maximum changed-input reasons retained in [`MantleCacheDiffSummary::changed_inputs`].
pub const MAX_DIFF_REASONS: usize = 16;

/// Maximum Tailscale Mantle CAS `:7780` peers retained in [`MantleStatusSnapshot::cas_peer_health`].
pub const MAX_CAS_PEERS: usize = 32;

const DEFAULT_CAS_PORT: &str = "7780";

/// Maximum recent build outcomes previewed in compact UI readouts.
const MAX_RECENT_BUILD_PREVIEW: usize = 4;

/// Maximum changed-input reasons previewed in compact UI readouts.
const MAX_DIFF_REASON_PREVIEW: usize = 3;

const PROVENANCE_COMMIT_PREVIEW_CHARS: usize = 12;
const PROVENANCE_HASH_PREVIEW_CHARS: usize = 16;
const PERCENT_SCALE: u128 = 100;

/// Reproducibility verification state for the latest Mantle build.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MantleReproducibilityState {
    #[default]
    None,
    SingleHost,
    VerifiedDualHost,
    Equivocation,
}

impl serde::Serialize for MantleReproducibilityState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for MantleReproducibilityState {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ReproVisitor;
        impl serde::de::Visitor<'_> for ReproVisitor {
            type Value = MantleReproducibilityState;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(
                    "one of \"none\", \"single_host\", \"verified_dual_host\", \"equivocation\"",
                )
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "none" => Ok(MantleReproducibilityState::None),
                    "single_host" => Ok(MantleReproducibilityState::SingleHost),
                    "verified_dual_host" => Ok(MantleReproducibilityState::VerifiedDualHost),
                    "equivocation" => Ok(MantleReproducibilityState::Equivocation),
                    other => Err(E::unknown_variant(
                        other,
                        &["none", "single_host", "verified_dual_host", "equivocation"],
                    )),
                }
            }
        }
        deserializer.deserialize_str(ReproVisitor)
    }
}

impl MantleReproducibilityState {
    /// Canonical snake_case wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::SingleHost => "single_host",
            Self::VerifiedDualHost => "verified_dual_host",
            Self::Equivocation => "equivocation",
        }
    }

    /// Parses a wire snake_case label into [`Self`], defaulting unknown labels to [`Self::None`].
    #[must_use]
    pub fn from_wire_str(raw: &str) -> Self {
        match raw {
            "single_host" => Self::SingleHost,
            "verified_dual_host" => Self::VerifiedDualHost,
            "equivocation" => Self::Equivocation,
            _ => Self::None,
        }
    }

    /// Operator-facing NASA-1975 badge label.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::VerifiedDualHost => "VERIFIED 2-HOST",
            Self::SingleHost => "SINGLE HOST",
            Self::Equivocation => "EQUIVOCATION",
            Self::None => "NONE",
        }
    }

    /// Semantic signal tone for cockpit badge rendering.
    #[must_use]
    pub const fn signal_tone(self) -> crate::core::SignalTone {
        match self {
            Self::VerifiedDualHost => crate::core::SignalTone::Success,
            Self::SingleHost => crate::core::SignalTone::Info,
            Self::Equivocation => crate::core::SignalTone::Danger,
            Self::None => crate::core::SignalTone::Queued,
        }
    }
}

const fn default_reproducibility() -> MantleReproducibilityState {
    MantleReproducibilityState::None
}

/// Bounded cache-miss diff summary comparing two consecutive Mantle build receipts.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MantleCacheDiffSummary {
    #[serde(default = "crate::core::schema::empty_string")]
    pub previous_receipt: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub current_receipt: String,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub changed_inputs: Vec<String>,
    #[serde(default = "crate::core::schema::empty_string")]
    pub summary: String,
}

impl MantleCacheDiffSummary {
    /// Truncates `changed_inputs` in place to [`MAX_DIFF_REASONS`].
    pub fn enforce_bounds(&mut self) {
        self.changed_inputs.truncate(MAX_DIFF_REASONS);
    }

    /// Formats a single-line operator readout for the cache-miss diff panel row.
    #[must_use]
    pub fn format_readout(&self) -> String {
        let summary_text = if self.summary.trim().is_empty() {
            "no summary".to_owned()
        } else {
            self.summary.trim().to_owned()
        };
        if self.changed_inputs.is_empty() {
            return summary_text;
        }
        let shown: Vec<&str> = self
            .changed_inputs
            .iter()
            .take(MAX_DIFF_REASON_PREVIEW)
            .map(String::as_str)
            .collect();
        let remaining = self.changed_inputs.len().saturating_sub(shown.len());
        if remaining > 0 {
            format!("{summary_text} [{} (+{remaining} more)]", shown.join(", "))
        } else {
            format!("{summary_text} [{}]", shown.join(", "))
        }
    }
}

/// Cryptographic provenance chain for the latest Mantle build (`commit -> aterm -> nar -> host`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MantleProvenanceChain {
    #[serde(default = "crate::core::schema::empty_string")]
    pub commit_sha: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub aterm_hash: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub nar_sha256: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub host_system_path: String,
}

impl MantleProvenanceChain {
    /// Formats the provenance chain as `commit -> aterm -> nar -> host`.
    #[must_use]
    pub fn format_chain(&self) -> String {
        let commit = abbreviate_or_dash(&self.commit_sha, PROVENANCE_COMMIT_PREVIEW_CHARS);
        let aterm = abbreviate_or_dash(&self.aterm_hash, PROVENANCE_HASH_PREVIEW_CHARS);
        let nar = abbreviate_or_dash(&self.nar_sha256, PROVENANCE_HASH_PREVIEW_CHARS);
        let host = if self.host_system_path.trim().is_empty() {
            "--".to_owned()
        } else {
            self.host_system_path.trim().to_owned()
        };
        format!("{commit} -> {aterm} -> {nar} -> {host}")
    }
}

fn abbreviate_or_dash(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "--".to_owned()
    } else {
        crate::core::abbreviate_id(trimmed, max_chars)
    }
}

/// One builder node in the Mantle builder pool.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MantleBuilderNode {
    #[serde(default = "crate::core::schema::empty_string")]
    pub host: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub address: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub role: String,
    #[serde(default = "crate::core::schema::bool_false")]
    pub online: bool,
}

/// Live reachability and health telemetry for one Tailscale Mantle CAS `:7780` peer.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MantleCasPeerHealth {
    #[serde(default = "crate::core::schema::empty_string")]
    pub host: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub address: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub cache_endpoint: String,
    #[serde(default = "crate::core::schema::bool_false")]
    pub reachable: bool,
    #[serde(default = "crate::core::schema::bool_false")]
    pub healthy: bool,
    #[serde(default = "crate::core::schema::none_option")]
    pub status_code: Option<u16>,
    #[serde(default = "crate::core::schema::none_option")]
    pub error: Option<String>,
}

impl MantleCasPeerHealth {
    /// Returns `true` when this CAS peer is both reachable and healthy.
    #[must_use]
    pub const fn is_online(&self) -> bool {
        self.reachable && self.healthy
    }

    /// Formats a compact per-peer status chip label (`britton-desktop :7780 OK`, `aspen3 :7780 DOWN`).
    #[must_use]
    pub fn format_chip_label(&self) -> String {
        let host = if self.host.trim().is_empty() {
            "peer"
        } else {
            self.host.trim()
        };
        let port = extract_endpoint_port(&self.cache_endpoint);
        let state = if self.is_online() {
            "OK"
        } else if self.reachable {
            "DEGRADED"
        } else {
            "DOWN"
        };
        format!("{host} :{port} {state}")
    }

    /// Semantic signal tone for cockpit CAS peer chip rendering.
    #[must_use]
    pub const fn signal_tone(&self) -> crate::core::SignalTone {
        if self.is_online() {
            crate::core::SignalTone::Success
        } else if self.reachable {
            crate::core::SignalTone::Warning
        } else {
            crate::core::SignalTone::Danger
        }
    }
}

fn extract_endpoint_port(endpoint: &str) -> &str {
    let trimmed = endpoint.trim();
    let without_scheme = trimmed
        .split_once("://")
        .map_or(trimmed, |(_, rest)| rest);
    let authority = without_scheme.split('/').next().unwrap_or(without_scheme);
    if let Some((_, port)) = authority.rsplit_once(':')
        && !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
    {
        return port;
    }
    DEFAULT_CAS_PORT
}

/// Summary of the most recent Mantle build execution observed by Kiln.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MantleLastBuildSummary {
    #[serde(default = "crate::core::schema::empty_string")]
    pub plan: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub outcome: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub cache: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub receipt_identity: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub nar_sha256: String,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub nar_size: u64,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub observed_at_ms: u64,
}

/// Read-only projection of `GET /api/mantle/status` (`kiln.mantle-status.v1`).
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MantleStatusSnapshot {
    #[serde(default = "crate::core::schema::empty_string")]
    pub schema: String,
    #[serde(default = "crate::core::schema::bool_false")]
    pub available: bool,
    #[serde(default = "crate::core::schema::bool_false")]
    pub doctor_ok: bool,
    #[serde(default = "crate::core::schema::empty_string")]
    pub mantle_bin: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub bwrap_bin: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub store_dir: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub state_dir: String,
    #[serde(default = "crate::core::schema::empty_string")]
    pub rust_cache_socket: String,
    #[serde(default = "crate::core::schema::bool_false")]
    pub rust_cache_online: bool,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub builder_pool: Vec<MantleBuilderNode>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub enrolled_projects: Vec<String>,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub cache_hits: u64,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub cache_misses: u64,
    #[serde(default = "crate::core::schema::none_option")]
    pub last_build: Option<MantleLastBuildSummary>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub recent_builds: Vec<MantleLastBuildSummary>,
    #[serde(default = "crate::core::schema::none_option")]
    pub last_cache_diff: Option<MantleCacheDiffSummary>,
    #[serde(default = "default_reproducibility")]
    pub reproducibility: MantleReproducibilityState,
    #[serde(default = "crate::core::schema::none_option")]
    pub provenance: Option<MantleProvenanceChain>,
    #[serde(default = "crate::core::schema::empty_vec")]
    pub cas_peer_health: Vec<MantleCasPeerHealth>,
}

impl MantleStatusSnapshot {
    /// Enforces [`MAX_RECENT_BUILDS`], [`MAX_DIFF_REASONS`], and [`MAX_CAS_PEERS`] bounds in place.
    pub fn enforce_bounds(&mut self) {
        self.recent_builds.truncate(MAX_RECENT_BUILDS);
        self.cas_peer_health.truncate(MAX_CAS_PEERS);
        if let Some(diff) = &mut self.last_cache_diff {
            diff.enforce_bounds();
        }
    }

    /// Returns `true` when Mantle is available and `mantle doctor` passes.
    #[must_use]
    pub const fn is_healthy(&self) -> bool {
        self.available && self.doctor_ok
    }

    /// Returns the whole-percentage cache hit rate (`0..=100`), or `None` when
    /// no cache lookups (`cache_hits + cache_misses == 0`) have been recorded.
    #[must_use]
    pub fn cache_hit_rate_pct(&self) -> Option<u8> {
        let hits = u128::from(self.cache_hits);
        let misses = u128::from(self.cache_misses);
        let total = hits.saturating_add(misses);
        if total == 0 {
            return None;
        }
        let pct = hits
            .saturating_mul(PERCENT_SCALE)
            .checked_div(total)
            .unwrap_or(0)
            .min(PERCENT_SCALE);
        u8::try_from(pct).ok()
    }

    /// Returns the count of online builders in [`Self::builder_pool`].
    #[must_use]
    pub fn online_builder_count(&self) -> usize {
        self.builder_pool.iter().filter(|node| node.online).count()
    }

    /// Returns the count of reachable and healthy peers in [`Self::cas_peer_health`].
    #[must_use]
    pub fn online_cas_peer_count(&self) -> usize {
        self.cas_peer_health
            .iter()
            .filter(|peer| peer.is_online())
            .count()
    }

    /// Formats the concise `CAS MESH: X/Y ONLINE` badge label and signal tone when peers are reported.
    #[must_use]
    pub fn cas_mesh_badge(&self) -> Option<(String, crate::core::SignalTone)> {
        if self.cas_peer_health.is_empty() {
            return None;
        }
        let online = self.online_cas_peer_count();
        let total = self.cas_peer_health.len();
        let tone = if online == total {
            crate::core::SignalTone::Success
        } else if online > 0 {
            crate::core::SignalTone::Warning
        } else {
            crate::core::SignalTone::Danger
        };
        Some((format!("CAS MESH: {online}/{total} ONLINE"), tone))
    }

    /// Formats a compact, single-line NASA-1975 status indicator.
    #[must_use]
    pub fn format_compact_status(&self) -> String {
        let state = if !self.available {
            "MANTLE OFFLINE"
        } else if self.doctor_ok {
            "MANTLE OK"
        } else {
            "MANTLE DEGRADED"
        };
        let online = self.online_builder_count();
        let total_builders = self.builder_pool.len();
        let cache = match self.cache_hit_rate_pct() {
            Some(pct) => {
                let total_lookups = self.cache_hits.saturating_add(self.cache_misses);
                format!("HIT {pct}% ({}/{total_lookups})", self.cache_hits)
            }
            None => "HIT --".to_owned(),
        };
        format!("{state} | {online}/{total_builders} BUILDERS | {cache}")
    }

    /// Formats a compact summary of [`Self::recent_builds`] count and latest outcomes.
    #[must_use]
    pub fn format_recent_builds_summary(&self) -> String {
        if self.recent_builds.is_empty() {
            return "RECENT BUILDS (0): none recorded".to_owned();
        }
        let items: Vec<String> = self
            .recent_builds
            .iter()
            .rev()
            .take(MAX_RECENT_BUILD_PREVIEW)
            .map(|entry| {
                let outcome = if entry.outcome.trim().is_empty() {
                    "unknown"
                } else {
                    entry.outcome.trim()
                };
                let cache = if entry.cache.trim().is_empty() {
                    "--"
                } else {
                    entry.cache.trim()
                };
                format!("{outcome}/{cache}")
            })
            .collect();
        let total = self.recent_builds.len();
        let omitted = total.saturating_sub(items.len());
        if omitted > 0 {
            format!(
                "RECENT BUILDS ({total}): {} (+{omitted} older)",
                items.join(", ")
            )
        } else {
            format!("RECENT BUILDS ({total}): {}", items.join(", "))
        }
    }
}

/// Parses a `GET /api/mantle/status` JSON object into [`MantleStatusSnapshot`].
///
/// Returns `None` if `val` is not a JSON object or fails deserialization.
#[must_use]
pub fn parse_mantle_status_json(val: &serde_json::Value) -> Option<MantleStatusSnapshot> {
    if !val.is_object() {
        return None;
    }
    let mut snap = serde_json::from_value::<MantleStatusSnapshot>(val.clone()).ok()?;
    snap.enforce_bounds();
    Some(snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wire_contract_and_computes_metrics() {
        let raw = serde_json::json!({
            "schema": "kiln.mantle-status.v1",
            "available": true,
            "doctor_ok": true,
            "mantle_bin": "/run/current-system/sw/bin/mantle",
            "bwrap_bin": "/run/current-system/sw/bin/bwrap",
            "store_dir": "/var/lib/kiln-mantle/store",
            "state_dir": "/var/lib/kiln-mantle/state",
            "rust_cache_socket": "/run/mantle-rust-cache/daemon.sock",
            "rust_cache_online": true,
            "builder_pool": [
                { "host": "britton-desktop", "address": "100.110.43.11", "role": "coordinator+builder", "online": true },
                { "host": "aspen3", "address": "100.110.43.12", "role": "builder", "online": false }
            ],
            "enrolled_projects": ["kiln", "bounded-exec", "cap-root"],
            "cache_hits": 3,
            "cache_misses": 1,
            "last_build": {
                "plan": "config/mantle-canary.ncl",
                "outcome": "success",
                "cache": "local_hit",
                "receipt_identity": "b3:0123456789abcdef",
                "nar_sha256": "dc1e7234567890ab",
                "nar_size": 136,
                "observed_at_ms": 1700000000000u64
            }
        });
        let snap = parse_mantle_status_json(&raw).unwrap_or_default();
        assert_eq!(snap.schema, MANTLE_STATUS_SCHEMA_V1);
        assert!(snap.is_healthy());
        assert_eq!(snap.online_builder_count(), 1);
        assert_eq!(snap.enrolled_projects.len(), 3);
        assert_eq!(snap.cache_hit_rate_pct(), Some(75));
        assert_eq!(
            snap.format_compact_status(),
            "MANTLE OK | 1/2 BUILDERS | HIT 75% (3/4)"
        );
        assert_eq!(snap.last_build.as_ref().map(|b| b.nar_size), Some(136));
        // Legacy v1 payloads default new Phase 2 fields cleanly.
        assert!(snap.recent_builds.is_empty());
        assert_eq!(snap.last_cache_diff, None);
        assert_eq!(snap.reproducibility, MantleReproducibilityState::None);
        assert_eq!(snap.provenance, None);
        assert!(snap.cas_peer_health.is_empty());
        assert_eq!(snap.cas_mesh_badge(), None);
    }

    #[test]
    fn parses_v2_telemetry_fields_and_enforces_bounds() {
        let mut builds = Vec::new();
        for idx in 0..(MAX_RECENT_BUILDS + 4) {
            builds.push(serde_json::json!({
                "plan": format!("plan-{idx}"),
                "outcome": if idx % 2 == 0 { "success" } else { "failed" },
                "cache": if idx % 2 == 0 { "local_hit" } else { "miss" },
                "receipt_identity": format!("b3:{idx:016x}"),
                "nar_sha256": format!("nar{idx:012x}"),
                "nar_size": idx as u64,
                "observed_at_ms": 1_700_000_000_000u64 + idx as u64,
            }));
        }
        let reasons: Vec<String> = (0..(MAX_DIFF_REASONS + 5))
            .map(|idx| format!("input-{idx}"))
            .collect();
        let raw = serde_json::json!({
            "schema": "kiln.mantle-status.v1",
            "available": true,
            "doctor_ok": true,
            "recent_builds": builds,
            "last_cache_diff": {
                "previous_receipt": "b3:prev",
                "current_receipt": "b3:curr",
                "changed_inputs": reasons,
                "summary": "2 derivation inputs drifted"
            },
            "reproducibility": "verified_dual_host",
            "provenance": {
                "commit_sha": "abcdef1234567890",
                "aterm_hash": "b3:11223344556677889900",
                "nar_sha256": "dc1e7234567890abcdef",
                "host_system_path": "x86_64-linux"
            }
        });
        let snap = parse_mantle_status_json(&raw).unwrap_or_default();
        assert_eq!(snap.recent_builds.len(), MAX_RECENT_BUILDS);
        assert_eq!(
            snap.last_cache_diff
                .as_ref()
                .map(|d| d.changed_inputs.len()),
            Some(MAX_DIFF_REASONS)
        );
        assert_eq!(
            snap.reproducibility,
            MantleReproducibilityState::VerifiedDualHost
        );
        assert_eq!(snap.reproducibility.badge_label(), "VERIFIED 2-HOST");
        assert!(snap.format_recent_builds_summary().starts_with("RECENT BUILDS (16):"));
        let diff_text = snap
            .last_cache_diff
            .as_ref()
            .map(MantleCacheDiffSummary::format_readout)
            .unwrap_or_default();
        assert!(diff_text.contains("2 derivation inputs drifted"));
        assert!(diff_text.contains("+13 more"));
        let prov_text = snap
            .provenance
            .as_ref()
            .map(MantleProvenanceChain::format_chain)
            .unwrap_or_default();
        assert!(prov_text.contains(" -> "));
        assert!(prov_text.ends_with(" -> x86_64-linux"));
    }

    #[test]
    fn handles_hit_rate_edge_cases_and_non_objects() {
        assert_eq!(parse_mantle_status_json(&serde_json::json!([])), None);
        assert_eq!(parse_mantle_status_json(&serde_json::json!(null)), None);

        let empty = parse_mantle_status_json(&serde_json::json!({})).unwrap_or_default();
        assert!(!empty.is_healthy());
        assert_eq!(empty.cache_hit_rate_pct(), None);
        assert_eq!(
            empty.format_compact_status(),
            "MANTLE OFFLINE | 0/0 BUILDERS | HIT --"
        );

        let max_snap = MantleStatusSnapshot {
            available: true,
            doctor_ok: false,
            cache_hits: u64::MAX,
            cache_misses: u64::MAX,
            ..MantleStatusSnapshot::default()
        };
        assert_eq!(max_snap.cache_hit_rate_pct(), Some(50));
        assert!(
            max_snap
                .format_compact_status()
                .starts_with("MANTLE DEGRADED")
        );

        // Unknown reproducibility wire values fail closed during serde deserialization.
        let bad_repro = serde_json::json!({
            "schema": "kiln.mantle-status.v1",
            "reproducibility": "bogus_state"
        });
        assert_eq!(parse_mantle_status_json(&bad_repro), None);
    }

    #[test]
    fn reproducibility_badge_labels_and_tones_cover_all_variants() {
        assert_eq!(
            MantleReproducibilityState::VerifiedDualHost.badge_label(),
            "VERIFIED 2-HOST"
        );
        assert_eq!(
            MantleReproducibilityState::SingleHost.badge_label(),
            "SINGLE HOST"
        );
        assert_eq!(
            MantleReproducibilityState::Equivocation.badge_label(),
            "EQUIVOCATION"
        );
        assert_eq!(MantleReproducibilityState::None.badge_label(), "NONE");
        assert_eq!(
            MantleReproducibilityState::from_wire_str("equivocation"),
            MantleReproducibilityState::Equivocation
        );
        assert_eq!(
            MantleReproducibilityState::from_wire_str("unexpected"),
            MantleReproducibilityState::None
        );
    }

    #[test]
    fn parses_cas_peer_health_enforces_bounds_and_formats_mesh_badges() {
        let raw = serde_json::json!({
            "schema": "kiln.mantle-status.v1",
            "available": true,
            "doctor_ok": true,
            "cas_peer_health": [
                {
                    "host": "britton-desktop",
                    "address": "100.110.43.11",
                    "cache_endpoint": "http://100.110.43.11:7780",
                    "reachable": true,
                    "healthy": true,
                    "status_code": 200,
                    "store_prefix": "/mantle/store",
                    "objects_count": 412
                },
                {
                    "host": "aspen3",
                    "address": "100.110.43.12",
                    "cache_endpoint": "http://100.110.43.12:7780",
                    "reachable": false,
                    "healthy": false,
                    "error": "connection refused"
                }
            ]
        });
        let snap = parse_mantle_status_json(&raw).unwrap_or_default();
        assert_eq!(snap.cas_peer_health.len(), 2);
        assert_eq!(snap.online_cas_peer_count(), 1);
        assert_eq!(
            snap.cas_mesh_badge(),
            Some((
                "CAS MESH: 1/2 ONLINE".to_owned(),
                crate::core::SignalTone::Warning
            ))
        );
        let first = snap.cas_peer_health.first().cloned().unwrap_or_default();
        assert_eq!(first.format_chip_label(), "britton-desktop :7780 OK");
        assert_eq!(first.signal_tone(), crate::core::SignalTone::Success);
        assert_eq!(first.status_code, Some(200));

        let second = snap.cas_peer_health.get(1).cloned().unwrap_or_default();
        assert_eq!(second.format_chip_label(), "aspen3 :7780 DOWN");
        assert_eq!(second.signal_tone(), crate::core::SignalTone::Danger);
        assert_eq!(second.error.as_deref(), Some("connection refused"));

        let degraded = MantleCasPeerHealth {
            host: "aspen2".to_owned(),
            cache_endpoint: "http://100.110.43.13:8890/healthz".to_owned(),
            reachable: true,
            healthy: false,
            status_code: Some(503),
            ..MantleCasPeerHealth::default()
        };
        assert_eq!(degraded.format_chip_label(), "aspen2 :8890 DEGRADED");
        assert_eq!(degraded.signal_tone(), crate::core::SignalTone::Warning);

        let fallback = MantleCasPeerHealth::default();
        assert_eq!(fallback.format_chip_label(), "peer :7780 DOWN");
        assert_eq!(fallback.signal_tone(), crate::core::SignalTone::Danger);

        let all_down = MantleStatusSnapshot {
            cas_peer_health: vec![second],
            ..MantleStatusSnapshot::default()
        };
        assert_eq!(
            all_down.cas_mesh_badge(),
            Some((
                "CAS MESH: 0/1 ONLINE".to_owned(),
                crate::core::SignalTone::Danger
            ))
        );

        let all_up = MantleStatusSnapshot {
            cas_peer_health: vec![first],
            ..MantleStatusSnapshot::default()
        };
        assert_eq!(
            all_up.cas_mesh_badge(),
            Some((
                "CAS MESH: 1/1 ONLINE".to_owned(),
                crate::core::SignalTone::Success
            ))
        );

        let oversize_peers: Vec<_> = (0..(MAX_CAS_PEERS + 6))
            .map(|idx| {
                serde_json::json!({
                    "host": format!("node-{idx}"),
                    "address": format!("100.110.43.{idx}"),
                    "cache_endpoint": format!("http://100.110.43.{idx}:7780"),
                    "reachable": true,
                    "healthy": true
                })
            })
            .collect();
        let bounded = parse_mantle_status_json(&serde_json::json!({
            "schema": "kiln.mantle-status.v1",
            "cas_peer_health": oversize_peers
        }))
        .unwrap_or_default();
        assert_eq!(bounded.cas_peer_health.len(), MAX_CAS_PEERS);
        assert_eq!(bounded.online_cas_peer_count(), MAX_CAS_PEERS);
    }
}
