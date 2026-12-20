//! Pure, zero-panic Server-Sent Events (SSE) parser for `GET /api/cockpit/events`.
//!
//! Decodes typed cockpit stream frames (`event: mantle_status`, `event: fleet_summary`,
//! `event: heartbeat`) with strict byte, line, and frame count caps so oversize or
//! malformed frames always fail closed.

/// Live cockpit SSE stream endpoint.
pub const COCKPIT_EVENTS_ROUTE: &str = "/api/cockpit/events";

/// Live Fleet Pulse HTTP snapshot endpoint (`kiln.fleet-pulse.v1`).
pub const COCKPIT_PULSE_ROUTE: &str = "/api/cockpit/pulse";

/// Live Mantle on-demand build dispatch endpoint.
pub const MANTLE_BUILD_ROUTE: &str = "/api/mantle/build";

/// Live Mantle canary build dispatch endpoint.
pub const MANTLE_CANARY_ROUTE: &str = "/api/mantle/canary";

/// Live Mantle cache-miss causal diff endpoint.
pub const MANTLE_DIFF_ROUTE: &str = "/api/mantle/diff";

/// Canonical wire schema identifier for `event: fleet_summary`.
pub const COCKPIT_FLEET_SUMMARY_SCHEMA_V1: &str = "kiln.cockpit-fleet-summary.v1";

/// Canonical wire schema identifier for `event: heartbeat`.
pub const COCKPIT_HEARTBEAT_SCHEMA_V1: &str = "kiln.cockpit-heartbeat.v1";

/// SSE event name carrying [`crate::core::MantleStatusSnapshot`].
pub const SSE_EVENT_MANTLE_STATUS: &str = "mantle_status";

/// SSE event name carrying [`CockpitFleetSummaryEvent`].
pub const SSE_EVENT_FLEET_SUMMARY: &str = "fleet_summary";

/// SSE event name carrying [`crate::core::FleetPulseSnapshot`] (`kiln.fleet-pulse.v1`).
pub const SSE_EVENT_FLEET_PULSE: &str = "fleet_pulse";

/// SSE event name carrying [`crate::core::RisingTideMatrixSnapshot`] (`aspen.rising-tide.matrix.v1` or `onixos.fleet-capability-report.v1`).
pub const SSE_EVENT_RISING_TIDE_MATRIX: &str = crate::core::SSE_EVENT_RISING_TIDE_MATRIX;

/// SSE event name carrying [`CockpitHeartbeatEvent`].
pub const SSE_EVENT_HEARTBEAT: &str = "heartbeat";

/// Maximum accepted byte length of one SSE frame (64 KiB).
pub const MAX_SSE_FRAME_BYTES: usize = 65_536;

/// Maximum accepted line count in one SSE frame.
pub const MAX_SSE_FRAME_LINES: usize = 256;

/// Maximum accepted byte length of one multi-frame SSE stream batch (512 KiB).
pub const MAX_SSE_STREAM_BYTES: usize = 524_288;

/// Maximum decoded events returned from one multi-frame SSE stream batch.
pub const MAX_SSE_BATCH_FRAMES: usize = 64;

/// Initial reconnect backoff delay for the live SSE stream (1 second).
pub const INITIAL_SSE_BACKOFF_MS: u64 = 1_000;

/// Maximum capped reconnect backoff delay for the live SSE stream (30 seconds).
pub const MAX_SSE_BACKOFF_MS: u64 = 30_000;

/// Maximum exponent shift used when computing deterministic exponential backoff.
const MAX_SSE_BACKOFF_SHIFT: u32 = 30;

/// Typed payload for `event: fleet_summary` frames on `GET /api/cockpit/events`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CockpitFleetSummaryEvent {
    #[serde(default = "crate::core::schema::empty_string")]
    pub schema: String,
    #[serde(default = "crate::core::schema::bool_false")]
    pub fleet_configured: bool,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub ci_version: u64,
    #[serde(default = "crate::core::schema::none_option")]
    pub fleet_version: Option<String>,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub builders_online: usize,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub builders_total: usize,
    #[serde(default = "crate::core::schema::zero_usize")]
    pub enrolled_projects: usize,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub observed_at_ms: u64,
}

/// Typed payload for `event: heartbeat` frames on `GET /api/cockpit/events`.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CockpitHeartbeatEvent {
    #[serde(default = "crate::core::schema::empty_string")]
    pub schema: String,
    #[serde(default = "crate::core::schema::zero_u64")]
    pub observed_at_ms: u64,
    #[serde(default = "crate::core::schema::bool_false")]
    pub mantle_healthy: bool,
}

/// Typed event decoded from `GET /api/cockpit/events`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CockpitSseEvent {
    MantleStatus(Box<crate::core::MantleStatusSnapshot>),
    FleetPulse(crate::core::FleetPulseSnapshot),
    RisingTideMatrix(Box<crate::core::RisingTideMatrixSnapshot>),
    FleetSummary(CockpitFleetSummaryEvent),
    Heartbeat(CockpitHeartbeatEvent),
}

/// Fail-closed error returned when an SSE frame or stream violates bounds or schema.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SseParseError {
    StreamTooLarge { len: usize, max: usize },
    FrameTooLarge { len: usize, max: usize },
    TooManyLines { count: usize, max: usize },
    TooManyFrames { count: usize, max: usize },
    MissingEventType,
    EmptyData,
    UnknownEvent(String),
    InvalidUtf8,
    InvalidJson { event: &'static str, detail: String },
}

impl std::fmt::Display for SseParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StreamTooLarge { len, max } => {
                write!(f, "SSE stream too large ({len} bytes > max {max})")
            }
            Self::FrameTooLarge { len, max } => {
                write!(f, "SSE frame too large ({len} bytes > max {max})")
            }
            Self::TooManyLines { count, max } => {
                write!(f, "SSE frame has too many lines ({count} > max {max})")
            }
            Self::TooManyFrames { count, max } => {
                write!(f, "SSE stream has too many frames ({count} > max {max})")
            }
            Self::MissingEventType => f.write_str("SSE frame missing event type"),
            Self::EmptyData => f.write_str("SSE frame missing data payload"),
            Self::UnknownEvent(name) => write!(f, "unknown SSE event type: {name}"),
            Self::InvalidUtf8 => f.write_str("SSE frame contains invalid UTF-8"),
            Self::InvalidJson { event, detail } => {
                write!(f, "invalid JSON for SSE event `{event}`: {detail}")
            }
        }
    }
}

impl std::error::Error for SseParseError {}

/// Strips one optional leading ASCII space per the WHATWG EventSource field-value rule.
fn strip_sse_field_value(raw: &str) -> &str {
    raw.strip_prefix(' ').unwrap_or(raw)
}

fn parse_json_object<T: serde::de::DeserializeOwned>(
    event: &'static str,
    payload: &str,
) -> Result<T, SseParseError> {
    let val: serde_json::Value =
        serde_json::from_str(payload).map_err(|err| SseParseError::InvalidJson {
            event,
            detail: err.to_string(),
        })?;
    if !val.is_object() {
        return Err(SseParseError::InvalidJson {
            event,
            detail: "expected JSON object".to_owned(),
        });
    }
    serde_json::from_value(val).map_err(|err| SseParseError::InvalidJson {
        event,
        detail: err.to_string(),
    })
}

/// Parses a single SSE frame block (lines between blank-line delimiters).
///
/// Returns:
/// - `Ok(None)` for empty or comment/keepalive-only frames (e.g. `: keepalive`).
/// - `Ok(Some(event))` for a valid `mantle_status`, `fleet_summary`, or `heartbeat` frame.
/// - `Err(err)` fail-closed on oversize frames, too many lines, missing event/data,
///   unknown event types, or malformed/non-object JSON payloads.
pub fn parse_cockpit_sse_frame(raw_frame: &str) -> Result<Option<CockpitSseEvent>, SseParseError> {
    if raw_frame.len() > MAX_SSE_FRAME_BYTES {
        return Err(SseParseError::FrameTooLarge {
            len: raw_frame.len(),
            max: MAX_SSE_FRAME_BYTES,
        });
    }

    let mut event_name: Option<&str> = None;
    let mut data_lines: Vec<&str> = Vec::new();
    let mut line_count: usize = 0;

    for raw_line in raw_frame.split('\n') {
        line_count = line_count.saturating_add(1);
        if line_count > MAX_SSE_FRAME_LINES {
            return Err(SseParseError::TooManyLines {
                count: line_count,
                max: MAX_SSE_FRAME_LINES,
            });
        }
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() || line.starts_with(':') {
            continue;
        }
        let (field, value) = match line.split_once(':') {
            Some((k, v)) => (k, strip_sse_field_value(v)),
            None => (line, ""),
        };
        match field {
            "event" => {
                event_name = Some(value.trim());
            }
            "data" => {
                data_lines.push(value);
            }
            "id" | "retry" => {}
            _ => {}
        }
    }

    if event_name.is_none() && data_lines.is_empty() {
        return Ok(None);
    }

    let event = match event_name {
        Some(name) if !name.is_empty() => name,
        _ => return Err(SseParseError::MissingEventType),
    };

    if data_lines.is_empty() {
        return Err(SseParseError::EmptyData);
    }
    let payload = data_lines.join("\n");
    if payload.trim().is_empty() {
        return Err(SseParseError::EmptyData);
    }

    match event {
        SSE_EVENT_MANTLE_STATUS => {
            let mut snap: crate::core::MantleStatusSnapshot =
                parse_json_object(SSE_EVENT_MANTLE_STATUS, &payload)?;
            snap.enforce_bounds();
            Ok(Some(CockpitSseEvent::MantleStatus(Box::new(snap))))
        }
        SSE_EVENT_FLEET_PULSE => {
            let mut pulse: crate::core::FleetPulseSnapshot =
                parse_json_object(SSE_EVENT_FLEET_PULSE, &payload)?;
            if !pulse.schema.is_empty() && pulse.schema != crate::core::FLEET_PULSE_SCHEMA_V1 {
                return Err(SseParseError::InvalidJson {
                    event: SSE_EVENT_FLEET_PULSE,
                    detail: format!("unexpected fleet_pulse schema `{}`", pulse.schema),
                });
            }
            pulse.enforce_bounds();
            Ok(Some(CockpitSseEvent::FleetPulse(pulse)))
        }
        SSE_EVENT_RISING_TIDE_MATRIX => {
            let mut matrix =
                crate::core::parse_rising_tide_matrix_str(&payload).map_err(|err| {
                    SseParseError::InvalidJson {
                        event: SSE_EVENT_RISING_TIDE_MATRIX,
                        detail: err.to_string(),
                    }
                })?;
            matrix.enforce_bounds();
            Ok(Some(CockpitSseEvent::RisingTideMatrix(Box::new(matrix))))
        }
        SSE_EVENT_FLEET_SUMMARY => {
            let summary: CockpitFleetSummaryEvent =
                parse_json_object(SSE_EVENT_FLEET_SUMMARY, &payload)?;
            Ok(Some(CockpitSseEvent::FleetSummary(summary)))
        }
        SSE_EVENT_HEARTBEAT => {
            let beat: CockpitHeartbeatEvent = parse_json_object(SSE_EVENT_HEARTBEAT, &payload)?;
            Ok(Some(CockpitSseEvent::Heartbeat(beat)))
        }
        other => Err(SseParseError::UnknownEvent(other.to_owned())),
    }
}

/// Alias for [`parse_cockpit_sse_frame`] decoding a single cockpit SSE event frame.
pub fn parse_cockpit_sse_event(raw_frame: &str) -> Result<Option<CockpitSseEvent>, SseParseError> {
    parse_cockpit_sse_frame(raw_frame)
}

/// Parses a batch of blank-line-delimited SSE frames from `GET /api/cockpit/events`.
///
/// Rejects oversize streams (`> MAX_SSE_STREAM_BYTES`), excessive frame counts
/// (`> MAX_SSE_BATCH_FRAMES`), or any malformed frame fail-closed.
pub fn parse_cockpit_sse_stream(raw_stream: &str) -> Result<Vec<CockpitSseEvent>, SseParseError> {
    if raw_stream.len() > MAX_SSE_STREAM_BYTES {
        return Err(SseParseError::StreamTooLarge {
            len: raw_stream.len(),
            max: MAX_SSE_STREAM_BYTES,
        });
    }

    let mut events = Vec::new();
    let mut current_frame = String::new();
    let mut frame_blocks: usize = 0;

    for raw_line in raw_stream.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() {
            if !current_frame.is_empty() {
                frame_blocks = frame_blocks.saturating_add(1);
                if frame_blocks > MAX_SSE_BATCH_FRAMES {
                    return Err(SseParseError::TooManyFrames {
                        count: frame_blocks,
                        max: MAX_SSE_BATCH_FRAMES,
                    });
                }
                if let Some(event) = parse_cockpit_sse_frame(&current_frame)? {
                    events.push(event);
                }
                current_frame.clear();
            }
            continue;
        }
        if !current_frame.is_empty() {
            current_frame.push('\n');
        }
        let next_len = current_frame.len().saturating_add(line.len());
        if next_len > MAX_SSE_FRAME_BYTES {
            return Err(SseParseError::FrameTooLarge {
                len: next_len,
                max: MAX_SSE_FRAME_BYTES,
            });
        }
        current_frame.push_str(line);
    }

    if !current_frame.is_empty() {
        frame_blocks = frame_blocks.saturating_add(1);
        if frame_blocks > MAX_SSE_BATCH_FRAMES {
            return Err(SseParseError::TooManyFrames {
                count: frame_blocks,
                max: MAX_SSE_BATCH_FRAMES,
            });
        }
        if let Some(event) = parse_cockpit_sse_frame(&current_frame)? {
            events.push(event);
        }
    }

    Ok(events)
}

/// Deterministic exponential backoff delay (in milliseconds) for SSE reconnect `attempt`.
///
/// Attempt 1 starts at [`INITIAL_SSE_BACKOFF_MS`] (`1_000` ms) and doubles each
/// attempt up to [`MAX_SSE_BACKOFF_MS`] (`30_000` ms) without arithmetic overflow.
#[must_use]
pub const fn compute_sse_backoff_ms(attempt: u32) -> u64 {
    let shift = if attempt <= 1 {
        0
    } else {
        let raw = attempt - 1;
        if raw > MAX_SSE_BACKOFF_SHIFT {
            MAX_SSE_BACKOFF_SHIFT
        } else {
            raw
        }
    };
    let factor = 1u64 << shift;
    let delay = INITIAL_SSE_BACKOFF_MS.saturating_mul(factor);
    if delay > MAX_SSE_BACKOFF_MS {
        MAX_SSE_BACKOFF_MS
    } else {
        delay
    }
}

/// Pure connection lifecycle state for the cockpit live SSE stream.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SseConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Live {
        last_heartbeat_ms: u64,
        events_received: u64,
    },
    Reconnecting {
        attempt: u32,
        backoff_ms: u64,
    },
}

impl SseConnectionState {
    /// Transitions into [`Self::Connecting`] when opening a stream attempt.
    #[must_use]
    pub const fn on_connecting(self) -> Self {
        match self {
            Self::Live { .. } => self,
            Self::Disconnected | Self::Connecting | Self::Reconnecting { .. } => Self::Connecting,
        }
    }

    /// Records a successfully received SSE event or heartbeat at `observed_at_ms`.
    #[must_use]
    pub const fn on_event(self, observed_at_ms: u64) -> Self {
        match self {
            Self::Live {
                last_heartbeat_ms,
                events_received,
            } => Self::Live {
                last_heartbeat_ms: if observed_at_ms > last_heartbeat_ms {
                    observed_at_ms
                } else {
                    last_heartbeat_ms
                },
                events_received: events_received.saturating_add(1),
            },
            Self::Disconnected | Self::Connecting | Self::Reconnecting { .. } => Self::Live {
                last_heartbeat_ms: observed_at_ms,
                events_received: 1,
            },
        }
    }

    /// Transitions to [`Self::Reconnecting`] with deterministic capped exponential backoff.
    #[must_use]
    pub const fn on_disconnect(self) -> Self {
        let next_attempt = match self {
            Self::Reconnecting { attempt, .. } => attempt.saturating_add(1),
            Self::Disconnected | Self::Connecting | Self::Live { .. } => 1,
        };
        Self::Reconnecting {
            attempt: next_attempt,
            backoff_ms: compute_sse_backoff_ms(next_attempt),
        }
    }

    /// Resets connection state to [`Self::Disconnected`] (e.g. on endpoint switch).
    #[must_use]
    pub const fn on_reset(self) -> Self {
        Self::Disconnected
    }

    /// Returns `true` iff the stream is currently [`Self::Live`].
    #[must_use]
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Live { .. })
    }

    /// Formats the compact NASA-1975 badge label for the `MANTLE EXECUTOR` panel.
    #[must_use]
    pub fn badge_label(self) -> String {
        match self {
            Self::Live { .. } => "SSE: LIVE".to_owned(),
            Self::Connecting => "SSE: CONNECTING".to_owned(),
            Self::Reconnecting {
                attempt,
                backoff_ms,
            } => format!(
                "SSE: RECONNECTING (#{attempt} · {}s)",
                backoff_ms.div_ceil(1_000)
            ),
            Self::Disconnected => "SSE: DISCONNECTED".to_owned(),
        }
    }

    /// Maps connection state to the cockpit signal palette tone.
    #[must_use]
    pub const fn signal_tone(self) -> crate::theme::SignalTone {
        match self {
            Self::Live { .. } => crate::theme::SignalTone::Success,
            Self::Connecting => crate::theme::SignalTone::Info,
            Self::Reconnecting { .. } => crate::theme::SignalTone::Warning,
            Self::Disconnected => crate::theme::SignalTone::Queued,
        }
    }
}

/// Pure, bounded incremental byte buffer for chunked SSE streams.
///
/// Accepts arbitrary TCP/HTTP/EventSource byte slices (including mid-line,
/// mid-CRLF, and mid-UTF-8 multi-byte character splits), yielding complete
/// decoded frames without panicking. Oversize frames reset the buffer fail-closed
/// so subsequent valid frames continue decoding cleanly.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SseStreamBuffer {
    buf: Vec<u8>,
    max_bytes: usize,
    line_has_content: bool,
}

impl Default for SseStreamBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl SseStreamBuffer {
    /// Creates an empty incremental SSE buffer capped at [`MAX_SSE_FRAME_BYTES`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_bytes(MAX_SSE_FRAME_BYTES)
    }

    /// Creates an empty incremental SSE buffer with an explicit byte cap
    /// clamped to `[1, MAX_SSE_FRAME_BYTES]`.
    #[must_use]
    pub fn with_max_bytes(max_bytes: usize) -> Self {
        let clamped = max_bytes.clamp(1, MAX_SSE_FRAME_BYTES);
        Self {
            buf: Vec::new(),
            max_bytes: clamped,
            line_has_content: false,
        }
    }

    /// Returns the number of buffered partial-frame bytes currently retained.
    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Returns `true` when no partial-frame bytes are buffered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Clears any buffered partial-frame bytes and line state.
    pub fn clear(&mut self) {
        self.buf.clear();
        self.line_has_content = false;
    }

    /// Feeds one arbitrary byte chunk into the stream buffer and returns all
    /// completed events (or fail-closed parse errors) delimited in this chunk.
    #[must_use]
    pub fn push_chunk(&mut self, chunk: &[u8]) -> Vec<Result<CockpitSseEvent, SseParseError>> {
        if chunk.len() > MAX_SSE_STREAM_BYTES {
            self.clear();
            return vec![Err(SseParseError::StreamTooLarge {
                len: chunk.len(),
                max: MAX_SSE_STREAM_BYTES,
            })];
        }

        let mut out = Vec::new();
        for &byte in chunk {
            if byte == b'\r' {
                continue;
            }
            if byte == b'\n' {
                if !self.line_has_content {
                    if !self.buf.is_empty() {
                        if out.len() >= MAX_SSE_BATCH_FRAMES {
                            self.clear();
                            out.push(Err(SseParseError::TooManyFrames {
                                count: out.len().saturating_add(1),
                                max: MAX_SSE_BATCH_FRAMES,
                            }));
                            return out;
                        }
                        if let Some(res) = self.flush_buffered_frame() {
                            out.push(res);
                        }
                    }
                } else {
                    if self.buf.len() >= self.max_bytes {
                        let len = self.buf.len().saturating_add(1);
                        let max = self.max_bytes;
                        self.clear();
                        out.push(Err(SseParseError::FrameTooLarge { len, max }));
                        return out;
                    }
                    self.buf.push(b'\n');
                    self.line_has_content = false;
                }
                continue;
            }

            if self.buf.len() >= self.max_bytes {
                let len = self.buf.len().saturating_add(1);
                let max = self.max_bytes;
                self.clear();
                out.push(Err(SseParseError::FrameTooLarge { len, max }));
                return out;
            }
            self.buf.push(byte);
            self.line_has_content = true;
        }
        out
    }

    fn flush_buffered_frame(&mut self) -> Option<Result<CockpitSseEvent, SseParseError>> {
        let result = match std::str::from_utf8(&self.buf) {
            Ok(frame_str) => match parse_cockpit_sse_frame(frame_str) {
                Ok(Some(event)) => Some(Ok(event)),
                Ok(None) => None,
                Err(err) => Some(Err(err)),
            },
            Err(_) => Some(Err(SseParseError::InvalidUtf8)),
        };
        self.clear();
        result
    }
}

/// Applies one decoded [`CockpitSseEvent`] into a [`crate::core::CockpitSnapshot`] in-place.
///
/// Updates live `mantle_status`, `builders_online`/`builders_total`, and
/// monotonic `last_heartbeat_ms` / `observed_at_ms` without mutating unrelated fields.
pub fn apply_cockpit_sse_event(
    state_snapshot: &mut crate::core::CockpitSnapshot,
    event: CockpitSseEvent,
) {
    match event {
        CockpitSseEvent::MantleStatus(mut mantle) => {
            mantle.enforce_bounds();
            state_snapshot.builders_online = mantle.online_builder_count();
            state_snapshot.builders_total = mantle.builder_pool.len();
            if let Some(last) = &mantle.last_build
                && last.observed_at_ms > state_snapshot.observed_at_ms
            {
                state_snapshot.observed_at_ms = last.observed_at_ms;
            }
            state_snapshot.mantle_status = Some(*mantle);
        }
        CockpitSseEvent::FleetPulse(mut pulse) => {
            pulse.enforce_bounds();
            if pulse.observed_at_ms > state_snapshot.observed_at_ms {
                state_snapshot.observed_at_ms = pulse.observed_at_ms;
            }
            if pulse.observed_at_ms > state_snapshot.last_heartbeat_ms {
                state_snapshot.last_heartbeat_ms = pulse.observed_at_ms;
            }
            state_snapshot.fleet_pulse = Some(pulse);
        }
        CockpitSseEvent::RisingTideMatrix(mut matrix) => {
            matrix.enforce_bounds();
            if let Some(observed_at_ms) = matrix.observed_at_ms {
                if observed_at_ms > state_snapshot.observed_at_ms {
                    state_snapshot.observed_at_ms = observed_at_ms;
                }
                if observed_at_ms > state_snapshot.last_heartbeat_ms {
                    state_snapshot.last_heartbeat_ms = observed_at_ms;
                }
            }
            state_snapshot.rising_tide_matrix = Some(*matrix);
        }
        CockpitSseEvent::FleetSummary(summary) => {
            state_snapshot.builders_online = summary.builders_online;
            state_snapshot.builders_total = summary.builders_total;
            if summary.observed_at_ms > state_snapshot.observed_at_ms {
                state_snapshot.observed_at_ms = summary.observed_at_ms;
            }
            if summary.observed_at_ms > state_snapshot.last_heartbeat_ms {
                state_snapshot.last_heartbeat_ms = summary.observed_at_ms;
            }
        }
        CockpitSseEvent::Heartbeat(beat) => {
            if beat.observed_at_ms > state_snapshot.last_heartbeat_ms {
                state_snapshot.last_heartbeat_ms = beat.observed_at_ms;
            }
            if beat.observed_at_ms > state_snapshot.observed_at_ms {
                state_snapshot.observed_at_ms = beat.observed_at_ms;
            }
            if let Some(mantle) = state_snapshot.mantle_status.as_mut() {
                if beat.mantle_healthy {
                    mantle.available = true;
                    mantle.doctor_ok = true;
                } else {
                    mantle.doctor_ok = false;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_constants_match_server_contract() {
        assert_eq!(COCKPIT_EVENTS_ROUTE, "/api/cockpit/events");
        assert_eq!(COCKPIT_PULSE_ROUTE, "/api/cockpit/pulse");
        assert_eq!(MANTLE_BUILD_ROUTE, "/api/mantle/build");
        assert_eq!(MANTLE_CANARY_ROUTE, "/api/mantle/canary");
        assert_eq!(MANTLE_DIFF_ROUTE, "/api/mantle/diff");
    }

    #[test]
    fn parses_and_applies_fleet_pulse_sse_event() {
        let frame = concat!(
            "event: fleet_pulse\n",
            "data: {\"schema\":\"kiln.fleet-pulse.v1\",\"observed_at_ms\":1765000001000,",
            "\"active_agents\":[{\"claim_id\":\"c1\",\"host\":\"britton-desktop\",\"tool\":\"antigravity\",\"fence\":4162,\"expires_in_secs\":1800,\"touched_count\":3}],",
            "\"hosts\":[{\"host\":\"britton-desktop\",\"ready\":true,\"smoke_passed\":true,\"config_synced\":true,\"active_agents\":6,\"gpu_util_pct\":42,\"vram_used_mib\":18432,\"vram_total_mib\":24576,\"active_vms\":2,\"cas_http_online\":true}]}\n"
        );
        let parsed = parse_cockpit_sse_event(frame);
        assert!(parsed.is_ok());
        let Some(CockpitSseEvent::FleetPulse(pulse)) = parsed.ok().flatten() else {
            return;
        };
        assert_eq!(pulse.active_agents.len(), 1);
        assert_eq!(pulse.hosts.len(), 1);

        let mut snap = crate::core::CockpitSnapshot::default();
        apply_cockpit_sse_event(&mut snap, CockpitSseEvent::FleetPulse(pulse));
        assert_eq!(snap.observed_at_ms, 1_765_000_001_000);
        assert_eq!(snap.last_heartbeat_ms, 1_765_000_001_000);
        assert_eq!(
            snap.host_pulse("britton-desktop").map(|h| h.active_agents),
            Some(6)
        );

        let bad_schema = "event: fleet_pulse\ndata: {\"schema\":\"kiln.fleet-pulse.v99\"}";
        assert!(matches!(
            parse_cockpit_sse_event(bad_schema),
            Err(SseParseError::InvalidJson {
                event: SSE_EVENT_FLEET_PULSE,
                ..
            })
        ));
    }

    #[test]
    fn parses_all_three_event_types_and_comments_in_stream() {
        let stream = concat!(
            ": keepalive\n\n",
            "event: mantle_status\n",
            "data: {\"schema\":\"kiln.mantle-status.v1\",\"available\":true,\"doctor_ok\":true,\"reproducibility\":\"verified_dual_host\"}\n\n",
            "event: fleet_summary\n",
            "data: {\"schema\":\"kiln.cockpit-fleet-summary.v1\",\"fleet_configured\":true,\"ci_version\":7,\"fleet_version\":\"rv-42\",\"builders_online\":2,\"builders_total\":2,\"enrolled_projects\":3,\"observed_at_ms\":1700000000000}\n\n",
            "event: heartbeat\n",
            "data: {\"schema\":\"kiln.cockpit-heartbeat.v1\",\"observed_at_ms\":1700000005000,\"mantle_healthy\":true}\n\n"
        );
        let parsed = parse_cockpit_sse_stream(stream);
        assert!(parsed.is_ok());
        let events = parsed.unwrap_or_default();
        assert_eq!(events.len(), 3);
        assert!(matches!(
            events.first(),
            Some(CockpitSseEvent::MantleStatus(snap))
                if snap.is_healthy()
                    && snap.reproducibility == crate::core::MantleReproducibilityState::VerifiedDualHost
        ));
        assert!(matches!(
            events.get(1),
            Some(CockpitSseEvent::FleetSummary(summary))
                if summary.fleet_configured
                    && summary.ci_version == 7
                    && summary.fleet_version.as_deref() == Some("rv-42")
                    && summary.builders_online == 2
        ));
        assert!(matches!(
            events.get(2),
            Some(CockpitSseEvent::Heartbeat(beat))
                if beat.observed_at_ms == 1_700_000_005_000 && beat.mantle_healthy
        ));
    }

    #[test]
    fn parses_multiline_data_and_crlf_delimiters() {
        let frame = concat!(
            ": preamble comment\r\n",
            "id: 99\r\n",
            "retry: 5000\r\n",
            "event: heartbeat\r\n",
            "data: {\r\n",
            "data:   \"schema\": \"kiln.cockpit-heartbeat.v1\",\r\n",
            "data:   \"observed_at_ms\": 42,\r\n",
            "data:   \"mantle_healthy\": false\r\n",
            "data: }\r\n"
        );
        let parsed = parse_cockpit_sse_frame(frame);
        assert_eq!(
            parsed,
            Ok(Some(CockpitSseEvent::Heartbeat(CockpitHeartbeatEvent {
                schema: COCKPIT_HEARTBEAT_SCHEMA_V1.to_owned(),
                observed_at_ms: 42,
                mantle_healthy: false,
            })))
        );
    }

    #[test]
    fn comment_and_keepalive_only_frames_return_none() {
        assert_eq!(parse_cockpit_sse_frame(": keepalive"), Ok(None));
        assert_eq!(parse_cockpit_sse_frame(": line 1\n: line 2\n"), Ok(None));
        assert_eq!(parse_cockpit_sse_frame(""), Ok(None));
    }

    #[test]
    fn rejects_malformed_json_and_non_object_payloads() {
        let bad_json = "event: heartbeat\ndata: {not-valid-json";
        assert!(matches!(
            parse_cockpit_sse_frame(bad_json),
            Err(SseParseError::InvalidJson {
                event: SSE_EVENT_HEARTBEAT,
                ..
            })
        ));

        let array_json = "event: mantle_status\ndata: [1, 2, 3]";
        assert!(matches!(
            parse_cockpit_sse_frame(array_json),
            Err(SseParseError::InvalidJson {
                event: SSE_EVENT_MANTLE_STATUS,
                ..
            })
        ));
    }

    #[test]
    fn rejects_unknown_events_missing_fields_and_oversize_frames() {
        assert_eq!(
            parse_cockpit_sse_frame("event: unknown_kind\ndata: {}"),
            Err(SseParseError::UnknownEvent("unknown_kind".to_owned()))
        );
        assert_eq!(
            parse_cockpit_sse_frame("data: {}"),
            Err(SseParseError::MissingEventType)
        );
        assert_eq!(
            parse_cockpit_sse_frame("event: heartbeat\n"),
            Err(SseParseError::EmptyData)
        );

        let oversize_frame = format!(
            "event: heartbeat\ndata: {}",
            "x".repeat(MAX_SSE_FRAME_BYTES)
        );
        assert!(matches!(
            parse_cockpit_sse_frame(&oversize_frame),
            Err(SseParseError::FrameTooLarge { .. })
        ));

        let too_many_lines = ": c\n".repeat(MAX_SSE_FRAME_LINES + 2);
        assert!(matches!(
            parse_cockpit_sse_frame(&too_many_lines),
            Err(SseParseError::TooManyLines { .. })
        ));

        let too_many_frames =
            "event: heartbeat\ndata: {\"observed_at_ms\":1,\"mantle_healthy\":true}\n\n"
                .repeat(MAX_SSE_BATCH_FRAMES + 1);
        assert!(matches!(
            parse_cockpit_sse_stream(&too_many_frames),
            Err(SseParseError::TooManyFrames { .. })
        ));
    }

    #[test]
    fn stream_buffer_handles_chunked_line_crlf_and_multibyte_utf8_splits() {
        let mut buf = SseStreamBuffer::new();
        let full = concat!(
            ": keepalive\r\n\r\n",
            "event: mantle_status\r\n",
            "data: {\"schema\":\"kiln.mantle-status.v1\",\"available\":true,\"doctor_ok\":true,\"enrolled_projects\":[\"kiln-🔥\"]}\r\n\r\n",
            "event: heartbeat\n",
            "data: {\"schema\":\"kiln.cockpit-heartbeat.v1\",\"observed_at_ms\":9001,\"mantle_healthy\":true}\n\n"
        );
        let bytes = full.as_bytes();
        // Feed in 3-byte chunks so multi-byte UTF-8 ("🔥" = 4 bytes) and "\r\n\r\n" are split mid-sequence.
        let mut collected = Vec::new();
        for piece in bytes.chunks(3) {
            collected.extend(buf.push_chunk(piece));
        }
        assert!(buf.is_empty());
        assert_eq!(collected.len(), 2);
        assert!(matches!(
            collected.first(),
            Some(Ok(CockpitSseEvent::MantleStatus(snap)))
                if snap.is_healthy()
                    && snap.enrolled_projects.first().map(String::as_str) == Some("kiln-🔥")
        ));
        assert!(matches!(
            collected.get(1),
            Some(Ok(CockpitSseEvent::Heartbeat(beat)))
                if beat.observed_at_ms == 9_001 && beat.mantle_healthy
        ));
    }

    #[test]
    fn stream_buffer_resets_fail_closed_on_oversize_and_invalid_utf8() {
        let mut buf = SseStreamBuffer::with_max_bytes(64);
        let oversize = vec![b'a'; 80];
        let errs = buf.push_chunk(&oversize);
        assert_eq!(
            errs,
            vec![Err(SseParseError::FrameTooLarge { len: 65, max: 64 })]
        );
        assert!(buf.is_empty());

        // Subsequent valid frame decodes cleanly after oversize reset.
        let valid = b"event: heartbeat\ndata: {\"observed_at_ms\":77,\"mantle_healthy\":true}\n\n";
        // Use a larger buffer for the valid frame since it is ~70 bytes.
        let mut fresh = SseStreamBuffer::new();
        let _ = fresh.push_chunk(&vec![b'x'; MAX_SSE_FRAME_BYTES + 10]);
        assert!(fresh.is_empty());
        let recovered = fresh.push_chunk(valid);
        assert_eq!(recovered.len(), 1);
        assert!(matches!(
            recovered.first(),
            Some(Ok(CockpitSseEvent::Heartbeat(beat))) if beat.observed_at_ms == 77
        ));

        // Invalid UTF-8 inside a delimited frame fails closed and clears the buffer.
        let bad_utf8 = b"event: heartbeat\ndata: \xff\xfe\n\n";
        let utf8_res = fresh.push_chunk(bad_utf8);
        assert_eq!(utf8_res, vec![Err(SseParseError::InvalidUtf8)]);
        assert!(fresh.is_empty());

        // Oversize stream chunk fails closed immediately.
        let huge = vec![b'z'; MAX_SSE_STREAM_BYTES + 1];
        let stream_err = fresh.push_chunk(&huge);
        assert!(matches!(
            stream_err.first(),
            Some(Err(SseParseError::StreamTooLarge { .. }))
        ));
        assert!(fresh.is_empty());
    }

    #[test]
    fn connection_state_backoff_is_deterministic_and_capped() {
        assert_eq!(compute_sse_backoff_ms(0), 1_000);
        assert_eq!(compute_sse_backoff_ms(1), 1_000);
        assert_eq!(compute_sse_backoff_ms(2), 2_000);
        assert_eq!(compute_sse_backoff_ms(3), 4_000);
        assert_eq!(compute_sse_backoff_ms(4), 8_000);
        assert_eq!(compute_sse_backoff_ms(5), 16_000);
        assert_eq!(compute_sse_backoff_ms(6), MAX_SSE_BACKOFF_MS);
        assert_eq!(compute_sse_backoff_ms(100), MAX_SSE_BACKOFF_MS);
        assert_eq!(compute_sse_backoff_ms(u32::MAX), MAX_SSE_BACKOFF_MS);

        let s0 = SseConnectionState::Disconnected;
        assert_eq!(s0.badge_label(), "SSE: DISCONNECTED");
        let s1 = s0.on_connecting();
        assert_eq!(s1, SseConnectionState::Connecting);
        assert_eq!(s1.badge_label(), "SSE: CONNECTING");

        let s2 = s1.on_event(1_000);
        assert_eq!(
            s2,
            SseConnectionState::Live {
                last_heartbeat_ms: 1_000,
                events_received: 1,
            }
        );
        assert!(s2.is_live());
        assert_eq!(s2.badge_label(), "SSE: LIVE");

        let s3 = s2.on_event(500);
        assert_eq!(
            s3,
            SseConnectionState::Live {
                last_heartbeat_ms: 1_000,
                events_received: 2,
            }
        );

        let r1 = s3.on_disconnect();
        assert_eq!(
            r1,
            SseConnectionState::Reconnecting {
                attempt: 1,
                backoff_ms: 1_000,
            }
        );
        assert!(r1.badge_label().starts_with("SSE: RECONNECTING"));

        let mut cur = r1;
        for _ in 0..10 {
            cur = cur.on_disconnect();
        }
        assert!(matches!(
            cur,
            SseConnectionState::Reconnecting {
                attempt: 11,
                backoff_ms: MAX_SSE_BACKOFF_MS,
            }
        ));
        assert_eq!(cur.on_reset(), SseConnectionState::Disconnected);
    }

    #[test]
    fn apply_cockpit_sse_event_updates_snapshot_in_place() {
        let mut snap = crate::core::CockpitSnapshot::default();

        let mantle = crate::core::MantleStatusSnapshot {
            schema: crate::core::MANTLE_STATUS_SCHEMA_V1.to_owned(),
            available: true,
            doctor_ok: true,
            builder_pool: vec![
                crate::core::MantleBuilderNode {
                    host: "britton-desktop".to_owned(),
                    role: "primary".to_owned(),
                    online: true,
                    ..crate::core::MantleBuilderNode::default()
                },
                crate::core::MantleBuilderNode {
                    host: "aspen3".to_owned(),
                    role: "worker".to_owned(),
                    online: false,
                    ..crate::core::MantleBuilderNode::default()
                },
            ],
            ..crate::core::MantleStatusSnapshot::default()
        };
        apply_cockpit_sse_event(&mut snap, CockpitSseEvent::MantleStatus(Box::new(mantle)));
        assert_eq!(snap.builders_online, 1);
        assert_eq!(snap.builders_total, 2);
        assert!(snap.mantle_status.as_ref().is_some_and(|m| m.is_healthy()));

        apply_cockpit_sse_event(
            &mut snap,
            CockpitSseEvent::FleetSummary(CockpitFleetSummaryEvent {
                schema: COCKPIT_FLEET_SUMMARY_SCHEMA_V1.to_owned(),
                fleet_configured: true,
                builders_online: 2,
                builders_total: 3,
                observed_at_ms: 10_000,
                ..CockpitFleetSummaryEvent::default()
            }),
        );
        assert_eq!(snap.builders_online, 2);
        assert_eq!(snap.builders_total, 3);
        assert_eq!(snap.last_heartbeat_ms, 10_000);
        assert_eq!(snap.observed_at_ms, 10_000);

        // Unhealthy heartbeat degrades mantle doctor_ok and advances timestamp.
        apply_cockpit_sse_event(
            &mut snap,
            CockpitSseEvent::Heartbeat(CockpitHeartbeatEvent {
                schema: COCKPIT_HEARTBEAT_SCHEMA_V1.to_owned(),
                observed_at_ms: 15_000,
                mantle_healthy: false,
            }),
        );
        assert_eq!(snap.last_heartbeat_ms, 15_000);
        assert!(snap.mantle_status.as_ref().is_some_and(|m| !m.is_healthy()));

        // Stale heartbeat does not regress last_heartbeat_ms, while healthy flag restores doctor_ok.
        apply_cockpit_sse_event(
            &mut snap,
            CockpitSseEvent::Heartbeat(CockpitHeartbeatEvent {
                schema: COCKPIT_HEARTBEAT_SCHEMA_V1.to_owned(),
                observed_at_ms: 12_000,
                mantle_healthy: true,
            }),
        );
        assert_eq!(snap.last_heartbeat_ms, 15_000);
        assert!(snap.mantle_status.as_ref().is_some_and(|m| m.is_healthy()));
    }

    #[test]
    fn parses_and_applies_rising_tide_matrix_sse_frame_and_fails_closed_on_empty_non_claims()
    -> Result<(), String> {
        let valid_json = serde_json::json!({
            "schema": crate::core::ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "observed_at_ms": 20_000u64,
            "rows": [{
                "repo": "OnixOS",
                "code_wired": "verified",
                "unit_verified": "verified",
                "chaoscontrol_vm_verified": "stale",
                "live_x86_64_verified": "not_recorded",
                "live_aarch64_verified": "not_applicable",
                "cross_host_verified": "not_recorded",
                "non_claims": ["sse-test-row-non-claim"]
            }],
            "non_claims": ["sse-test-matrix-non-claim"]
        });
        let frame = format!("event: {SSE_EVENT_RISING_TIDE_MATRIX}\ndata: {valid_json}\n");
        let parsed = parse_cockpit_sse_frame(&frame)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "expected rising_tide_matrix event".to_owned())?;
        let mut snap = crate::core::CockpitSnapshot::default();
        apply_cockpit_sse_event(&mut snap, parsed);
        assert_eq!(snap.observed_at_ms, 20_000);
        let Some(matrix) = snap.rising_tide_matrix.as_ref() else {
            return Err("expected rising_tide_matrix on snapshot".to_owned());
        };
        assert_eq!(matrix.verified_cells(), 2);
        assert_eq!(matrix.stale_cells(), 1);
        assert_eq!(matrix.not_recorded_cells(), 2);
        assert_eq!(matrix.not_applicable_cells(), 1);
        assert!(!matrix.promotion_ready());

        let invalid_json = serde_json::json!({
            "schema": crate::core::ONIXOS_FLEET_CAPABILITY_REPORT_SCHEMA_V1,
            "rows": [{
                "repo": "OnixOS",
                "code_wired": "verified",
                "unit_verified": "verified",
                "chaoscontrol_vm_verified": "verified",
                "live_x86_64_verified": "verified",
                "live_aarch64_verified": "verified",
                "cross_host_verified": "verified",
                "non_claims": ["row-nc"]
            }],
            "non_claims": []
        });
        let bad_frame = format!("event: {SSE_EVENT_RISING_TIDE_MATRIX}\ndata: {invalid_json}\n");
        let err = parse_cockpit_sse_frame(&bad_frame);
        assert!(matches!(
            err,
            Err(SseParseError::InvalidJson {
                event: SSE_EVENT_RISING_TIDE_MATRIX,
                ..
            })
        ));
        Ok(())
    }
}
