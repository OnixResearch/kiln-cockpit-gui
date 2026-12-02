//! 60 FPS gauge animator, freshness gate, bearer token sanitizer, and URL origin normalization.

/// Target frame interval for 60 FPS demand-driven gauge interpolation (`16.67 ms`).
pub const TARGET_FRAME_SECS: f32 = 1.0 / 60.0;
/// Convergence threshold (in percentage points) below which 60 FPS animation
/// snaps to target and yields back to 0% idle CPU.
pub const GAUGE_SETTLE_EPSILON: f32 = 0.15;
/// Maximum UTF-8 byte length for an operator prompt message sent to an attempt.
pub const MAX_ATTEMPT_PROMPT_BYTES: usize = 4_096;
/// Default number of terminal lines requested when capturing a Herdr pane (legacy plain text).
pub const DEFAULT_PANE_CAPTURE_LINES: u16 = 40;
/// Default number of terminal lines requested for ANSI visible pane capture.
pub const DEFAULT_ANSI_CAPTURE_LINES: u16 = 500;
/// Maximum number of terminal lines requested when capturing a Herdr pane.
pub const MAX_PANE_CAPTURE_LINES: u16 = 500;

const MAX_PCT_U64: u64 = 100;
const MS_PER_SECOND: u64 = 1_000;

fn pct_u64_to_f32(raw: u64) -> f32 {
    f32::from(u8::try_from(raw.min(MAX_PCT_U64)).unwrap_or(100))
}

/// Pure 60 FPS exponential-ease gauge interpolator for smooth host telemetry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GaugeAnimator {
    current: std::collections::BTreeMap<String, f32>,
    target: std::collections::BTreeMap<String, f32>,
}

impl GaugeAnimator {
    /// Update target percentages from the latest observed machine rows, pruning
    /// metrics for removed hosts or hosts whose telemetry became unavailable (`None`).
    pub fn set_targets(&mut self, machines: &[crate::core::MachineRow]) {
        let mut live_keys = std::collections::BTreeSet::new();
        for m in machines {
            if let Some(cpu) = m.cpu_pct {
                let key = format!("{}:cpu", m.name);
                self.set_metric(&key, pct_u64_to_f32(cpu));
                live_keys.insert(key);
            }
            if let Some(mem) = m.mem_pct {
                let key = format!("{}:mem", m.name);
                self.set_metric(&key, pct_u64_to_f32(mem));
                live_keys.insert(key);
            }
            if let Some(gpu) = m.gpu_pct {
                let key = format!("{}:gpu", m.name);
                self.set_metric(&key, pct_u64_to_f32(gpu));
                live_keys.insert(key);
            }
        }
        self.target.retain(|k, _| live_keys.contains(k));
        self.current.retain(|k, _| live_keys.contains(k));
    }

    fn set_metric(&mut self, key: &str, value: f32) {
        let clamped = if value.is_finite() {
            value.clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.target.insert(key.to_owned(), clamped);
        self.current.entry(key.to_owned()).or_insert(clamped);
    }

    /// Return the smoothed display percentage for `(machine, metric)`.
    #[must_use]
    pub fn display(&self, machine: &str, metric: &str, fallback: u64) -> f32 {
        self.current
            .get(&format!("{machine}:{metric}"))
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or_else(|| pct_u64_to_f32(fallback))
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

    /// Advance all active gauges by `dt_secs` (clamped to `[1ms, 50ms]`; non-finite
    /// deltas fall back safely to [`TARGET_FRAME_SECS`] without poisoning state).
    pub fn step(&mut self, dt_secs: f32) {
        let dt = if dt_secs.is_finite() {
            dt_secs.clamp(0.001, 0.05)
        } else {
            TARGET_FRAME_SECS
        };
        // Smooth critically damped-feel exponential ease (~180ms settle at 60fps).
        let alpha = 1.0 - (-14.0 * dt).exp();
        for (k, tgt) in &self.target {
            let cur = self
                .current
                .get(k)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(*tgt);
            let diff = tgt - cur;
            let next = if diff.abs() <= GAUGE_SETTLE_EPSILON {
                *tgt
            } else {
                (cur + diff * alpha).clamp(0.0, 100.0)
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
    if age_ms > crate::core::CONTROL_FRESHNESS_MS {
        return Err(format!(
            "BLOCKED (safety ladder): snapshot is stale ({}s > {}s); click Refresh before mutating.",
            age_ms / MS_PER_SECOND,
            crate::core::CONTROL_FRESHNESS_MS / MS_PER_SECOND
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

/// Trim surrounding whitespace and trailing slashes from a coordinator base URL
/// so path joining never emits double slashes (`//v1/...` or `//api/fleet/...`).
#[must_use]
pub fn normalize_base_url(base_url: &str) -> &str {
    base_url.trim().trim_end_matches('/')
}

/// Extract the RFC 6454 `scheme://authority` origin from `base_url` (stripping
/// any path, query, fragment, or trailing slash) for strict `Origin` header checks.
#[must_use]
pub fn extract_origin(base_url: &str) -> String {
    let normalized = normalize_base_url(base_url);
    if let Some((scheme, rest)) = normalized.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        format!("{scheme}://{authority}")
    } else {
        normalized.to_owned()
    }
}
