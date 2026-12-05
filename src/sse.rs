//! Pure, zero-panic Server-Sent Events (SSE) parser for `GET /api/cockpit/events`.
//!
//! Decodes typed cockpit stream frames (`event: mantle_status`, `event: fleet_summary`,
//! `event: heartbeat`) with strict byte, line, and frame count caps so oversize or
//! malformed frames always fail closed.

/// Live cockpit SSE stream endpoint.
pub const COCKPIT_EVENTS_ROUTE: &str = "/api/cockpit/events";

/// Live Mantle on-demand build dispatch endpoint.
pub const MANTLE_BUILD_ROUTE: &str = "/api/mantle/build";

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_constants_match_server_contract() {
        assert_eq!(COCKPIT_EVENTS_ROUTE, "/api/cockpit/events");
        assert_eq!(MANTLE_BUILD_ROUTE, "/api/mantle/build");
        assert_eq!(MANTLE_DIFF_ROUTE, "/api/mantle/diff");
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
}
