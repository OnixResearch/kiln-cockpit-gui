//! Pure Mantle Executor telemetry projection (`kiln.mantle-status.v1`) for `GET /api/mantle/status`.

/// Canonical wire schema identifier for `GET /api/mantle/status`.
pub const MANTLE_STATUS_SCHEMA_V1: &str = "kiln.mantle-status.v1";

const PERCENT_SCALE: u128 = 100;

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
}

impl MantleStatusSnapshot {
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
}

/// Parses a `GET /api/mantle/status` JSON object into [`MantleStatusSnapshot`].
///
/// Returns `None` if `val` is not a JSON object or fails deserialization.
#[must_use]
pub fn parse_mantle_status_json(val: &serde_json::Value) -> Option<MantleStatusSnapshot> {
    if !val.is_object() {
        return None;
    }
    serde_json::from_value::<MantleStatusSnapshot>(val.clone()).ok()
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
        assert!(max_snap.format_compact_status().starts_with("MANTLE DEGRADED"));
    }
}
