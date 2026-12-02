//! Pane capture, floor-control reads, watch polling, and SSE event probing.

use std::io::BufRead;

const MAX_SSE_EVENT_LINES: usize = 128;

/// Build the full coordinator SSE terminal stream URL for `(machine, pane_id)`,
/// appending `&connection=<id>` when `connection != "all"`.
#[must_use]
pub fn build_pane_stream_url(
    base_url: &str,
    machine: &str,
    pane_id: &str,
    observe: bool,
    connection: &str,
) -> Option<String> {
    let subpath = crate::core::build_pane_stream_subpath_for_connection(
        machine,
        pane_id,
        crate::core::DEFAULT_STREAM_HISTORY_LINES,
        observe,
        connection,
    )
    .ok()?;
    Some(crate::client::base::endpoint_url(base_url, &subpath))
}

/// Fetch live floor-control state for `(machine, pane_id)` via
/// `GET {prefix}/machines/{m}/windows/{p}/control`.
pub fn fetch_pane_control(
    base_url: &str,
    machine: &str,
    pane_id: &str,
) -> Result<kiln_fleet_core::wire_types::PaneControlStateDto, String> {
    let subpath = crate::core::build_pane_control_subpath(machine, pane_id)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let val = crate::client::wire::fetch_json(crate::client::base::agent(), &url)?;
    crate::core::parse_pane_control_state_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected pane control payload"))
}

/// Poll `GET /v1/watch?since=<rv>` (or `/api/fleet/watch?since=<rv>`),
/// surfacing `410 Gone` (and `400` stale/ahead cursor) as `WatchPollBatch { resync_required: true, .. }`.
pub fn poll_watch(base_url: &str, since_rv: u64) -> Result<crate::core::WatchPollBatch, String> {
    let agent = crate::client::base::agent();
    let url = crate::client::base::endpoint_url(base_url, &format!("/watch?since={since_rv}"));
    match crate::client::base::apply_auth(agent.get(&url)).call() {
        Ok(resp) => {
            let body = resp
                .into_string()
                .map_err(|err| format!("decode {url}: {err}"))?;
            crate::core::parse_watch_poll_batch(&body)
                .ok_or_else(|| format!("decode {url}: malformed watch payload"))
        }
        Err(ureq::Error::Status(410 | 400, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Ok(
                crate::core::parse_watch_poll_batch(&body).unwrap_or(crate::core::WatchPollBatch {
                    head_rv: 0,
                    bookmark_rv: 0,
                    events: Vec::new(),
                    resync_required: true,
                }),
            )
        }
        Err(err) => Err(crate::client::wire::format_ureq_error("GET", &url, err)),
    }
}

#[derive(Clone, Debug)]
pub enum WatchStepOutcome {
    Batch(crate::core::WatchPollBatch),
    Resynced {
        reason: String,
        snapshot: Box<crate::core::CockpitSnapshot>,
    },
}

/// Poll `/v1/watch?since=<rv>` and return the incremental [`crate::core::WatchPollBatch`] directly
/// for in-place application, falling back to a full `/v1/snapshot` fetch (scoped to
/// `connection`) only on `410 Gone` / `resync_required` / stale RV or transport error.
#[must_use]
pub fn poll_watch_or_resync_for_connection(
    base_url: &str,
    current_rv: u64,
    connection: &str,
) -> WatchStepOutcome {
    if current_rv == 0 {
        return WatchStepOutcome::Resynced {
            reason: "initial snapshot sync".to_owned(),
            snapshot: Box::new(crate::client::query::state::fetch_snapshot_for_connection(
                base_url, connection,
            )),
        };
    }
    match crate::client::poll_watch(base_url, current_rv) {
        Ok(batch) if !batch.resync_required => WatchStepOutcome::Batch(batch),
        Ok(_) => WatchStepOutcome::Resynced {
            reason: "410 resync_required".to_owned(),
            snapshot: Box::new(crate::client::query::state::fetch_snapshot_for_connection(
                base_url, connection,
            )),
        },
        Err(err) => WatchStepOutcome::Resynced {
            reason: format!("watch fallback: {err}"),
            snapshot: Box::new(crate::client::query::state::fetch_snapshot_for_connection(
                base_url, connection,
            )),
        },
    }
}

/// Probe the live `/api/events` SSE stream on `base_url` and return `Ok(event_name)`
/// once one live SSE event frame arrives (used by the SSE push listener).
pub fn wait_next_sse_event(base_url: &str) -> Result<String, String> {
    let base = crate::core::normalize_base_url(base_url);
    let url = format!("{base}/api/events");
    let resp = crate::client::base::apply_auth(
        crate::client::base::sse_agent()
            .get(&url)
            .set("Accept", "text/event-stream"),
    )
    .call()
    .map_err(|err| crate::client::wire::format_ureq_error("SSE", &url, err))?;
    let mut reader = std::io::BufReader::new(resp.into_reader());
    let mut line = String::new();
    let mut event_name = "message".to_owned();
    for _ in 0..MAX_SSE_EVENT_LINES {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|err| format!("SSE read: {err}"))?;
        if n == 0 {
            return Err("SSE stream closed".to_owned());
        }
        let trimmed = line.trim();
        if let Some(ev) = trimmed.strip_prefix("event:") {
            event_name = ev.trim().to_owned();
        } else if trimmed.starts_with("data:") {
            return Ok(event_name);
        }
    }
    Err("SSE frame cap exceeded".to_owned())
}

#[derive(Clone, Debug)]
pub struct PaneCaptureResult {
    pub label: String,
    pub machine: String,
    pub pane_id: String,
    pub text: String,
    pub osc_summary: Option<String>,
    pub columns: Option<u16>,
    pub rows: Option<u16>,
    pub truncated: bool,
    pub format: String,
}

fn decode_pane_capture(
    machine: &str,
    pane_id: &str,
    val: &serde_json::Value,
    is_ansi_request: bool,
) -> PaneCaptureResult {
    let raw_payload = val
        .get("ansi")
        .or_else(|| val.get("text"))
        .or_else(|| val.get("output"))
        .and_then(serde_json::Value::as_str);
    let osc_summary = raw_payload.and_then(crate::core::summarize_pane_osc7501);
    let text = raw_payload.unwrap_or("(empty pane capture)").to_owned();
    let columns = val
        .get("columns")
        .and_then(serde_json::Value::as_u64)
        .and_then(|v| u16::try_from(v).ok());
    let rows = val
        .get("rows")
        .and_then(serde_json::Value::as_u64)
        .and_then(|v| u16::try_from(v).ok());
    let is_truncated = val
        .get("truncated")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let format = val
        .get("format")
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            if is_ansi_request || val.get("ansi").is_some() {
                "ansi".to_owned()
            } else {
                "text".to_owned()
            }
        });
    PaneCaptureResult {
        label: format!("{machine}:{pane_id}"),
        machine: machine.to_owned(),
        pane_id: pane_id.to_owned(),
        text,
        osc_summary,
        columns,
        rows,
        truncated: is_truncated,
        format,
    }
}

pub fn capture_pane(
    base_url: &str,
    machine: &str,
    pane_id: &str,
    connection: &str,
) -> Result<PaneCaptureResult, String> {
    let base = crate::core::normalize_base_url(base_url);
    let agent = crate::client::base::agent();
    let ansi_subpath = crate::core::build_pane_capture_ansi_subpath_for_connection(
        machine,
        pane_id,
        crate::core::DEFAULT_ANSI_CAPTURE_LINES,
        connection,
    )?;
    let ansi_url = crate::client::base::endpoint_url(base, &ansi_subpath);
    let (val, is_ansi_request) = match crate::client::wire::post_json_value_allow_400_404(
        agent,
        base,
        &ansi_url,
        serde_json::json!({}),
    ) {
        crate::client::wire::PostJsonFallbackOutcome::Ok(val) => (val, true),
        crate::client::wire::PostJsonFallbackOutcome::Unsupported => {
            let legacy_subpath = crate::core::build_pane_capture_subpath_for_connection(
                machine,
                pane_id,
                crate::core::DEFAULT_PANE_CAPTURE_LINES,
                connection,
            )?;
            let legacy_url = crate::client::base::endpoint_url(base, &legacy_subpath);
            let val = crate::client::wire::post_json_value(
                agent,
                base,
                &legacy_url,
                &serde_json::json!({}),
            )
            .map_err(crate::client::base::MutationError::into_message)?;
            (val, false)
        }
        crate::client::wire::PostJsonFallbackOutcome::Err(err) => return Err(err),
    };
    Ok(decode_pane_capture(machine, pane_id, &val, is_ansi_request))
}
