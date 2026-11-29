//! Thin imperative HTTP + SSE client shell for `kiln-cockpit-gui`.

use std::io::{BufRead, BufReader};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::core::{
    CLAIM_RENEW_MINUTES, CockpitSnapshot, DEFAULT_LOCAL_URL, DEFAULT_REMOTE_URL, PendingMutation,
    api_prefix, parse_attempts_json, parse_claims_json, parse_machines_json, parse_windows_json,
    parse_work_json, summarize_pane_osc7501,
};

const HTTP_TIMEOUT: Duration = Duration::from_secs(4);

/// Persistent keep-alive HTTP/TLS connection pool (avoids per-poll TLS handshakes).
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(HTTP_TIMEOUT)
            .timeout_read(HTTP_TIMEOUT)
            .timeout_write(HTTP_TIMEOUT)
            .build()
    })
}

/// Persistent SSE agent with longer read timeout.
fn sse_agent() -> &'static ureq::Agent {
    static SSE_AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    SSE_AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(HTTP_TIMEOUT)
            .timeout_read(Duration::from_secs(20))
            .build()
    })
}

#[must_use]
pub fn unix_now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| {
        u64::try_from(d.as_millis()).unwrap_or(u64::MAX).max(1)
    })
}

/// Auto-select local loopback `http://127.0.0.1:8095` if reachable, else `https://kiln.blr.dev`.
#[must_use]
pub fn resolve_default_url() -> String {
    let client = agent();
    if client
        .get(&format!("{DEFAULT_LOCAL_URL}/v1/health"))
        .call()
        .is_ok()
    {
        DEFAULT_LOCAL_URL.to_owned()
    } else {
        DEFAULT_REMOTE_URL.to_owned()
    }
}

fn fetch_json(client: &ureq::Agent, url: &str) -> Result<Value, String> {
    let resp = client
        .get(url)
        .call()
        .map_err(|err| format!("GET {url}: {err}"))?;
    resp.into_json::<Value>()
        .map_err(|err| format!("decode {url}: {err}"))
}

#[must_use]
pub fn fetch_snapshot(base_url: &str) -> CockpitSnapshot {
    let client = agent();
    let prefix = api_prefix(base_url);
    let now_ms = unix_now_ms();
    let machines_res = fetch_json(client, &format!("{base_url}{prefix}/machines"));
    let claims_res = fetch_json(client, &format!("{base_url}{prefix}/claims"));
    let work_res = fetch_json(client, &format!("{base_url}{prefix}/work"));
    let attempts_res = fetch_json(client, &format!("{base_url}{prefix}/attempts"));
    let dispatch_res = fetch_json(client, &format!("{base_url}{prefix}/dispatch/status"));

    match machines_res {
        Ok(machines_val) => {
            let machines = parse_machines_json(&machines_val);
            let claims = claims_res
                .as_ref()
                .map(parse_claims_json)
                .unwrap_or_default();
            let work = work_res.as_ref().map(parse_work_json).unwrap_or_default();
            let attempts = attempts_res
                .as_ref()
                .map(parse_attempts_json)
                .unwrap_or_default();
            let mut panes = Vec::new();
            for m in &machines {
                if m.health == "available"
                    && let Ok(win_val) = fetch_json(
                        client,
                        &format!("{base_url}{prefix}/machines/{}/windows", m.name),
                    )
                {
                    panes.extend(parse_windows_json(&m.name, &win_val));
                }
            }
            let dispatch_state = dispatch_res
                .ok()
                .and_then(|v| {
                    v.get("state")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
                .unwrap_or_else(|| "unknown".to_owned());
            CockpitSnapshot {
                machines,
                claims,
                work,
                attempts,
                panes,
                dispatch_state,
                error: None,
                observed_at_ms: now_ms,
            }
        }
        Err(err) => CockpitSnapshot {
            machines: Vec::new(),
            claims: Vec::new(),
            work: Vec::new(),
            attempts: Vec::new(),
            panes: Vec::new(),
            dispatch_state: "unreachable".to_owned(),
            error: Some(err),
            observed_at_ms: 0,
        },
    }
}

/// Probe the live `/api/events` SSE stream on `base_url` and return `Ok(true)`
/// once one live SSE event frame arrives (used by the SSE push listener).
pub fn wait_next_sse_event(base_url: &str) -> Result<String, String> {
    let url = format!("{base_url}/api/events");
    let resp = sse_agent()
        .get(&url)
        .set("Accept", "text/event-stream")
        .call()
        .map_err(|err| format!("SSE {url}: {err}"))?;
    let mut reader = BufReader::new(resp.into_reader());
    let mut line = String::new();
    let mut event_name = "message".to_owned();
    for _ in 0..128 {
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

pub fn execute_mutation(base_url: &str, mutation: &PendingMutation) -> Result<String, String> {
    let client = agent();
    let prefix = api_prefix(base_url);
    let (subpath, payload, label) = match mutation {
        PendingMutation::DrainMachine { machine, draining } => (
            format!("/machines/{machine}/drain"),
            serde_json::json!({
                "draining": draining,
                "reason": "kiln-cockpit-gui operator action"
            }),
            if *draining {
                format!("Drained host {machine}.")
            } else {
                format!("Undrained host {machine}.")
            },
        ),
        PendingMutation::DispatchPause { pause } => (
            if *pause {
                "/dispatch/pause".to_owned()
            } else {
                "/dispatch/resume".to_owned()
            },
            serde_json::json!({ "reason": "kiln-cockpit-gui operator action" }),
            if *pause {
                "Fleet dispatch paused.".to_owned()
            } else {
                "Fleet dispatch resumed.".to_owned()
            },
        ),
        PendingMutation::RenewClaim {
            identity,
            fence,
            scope,
        } => (
            format!("/claims/{identity}/renew"),
            serde_json::json!({
                "fence": fence,
                "lease_minutes": CLAIM_RENEW_MINUTES
            }),
            format!("Renewed claim {scope} (+{CLAIM_RENEW_MINUTES}m)."),
        ),
        PendingMutation::ReleaseClaim {
            identity,
            fence,
            scope,
        } => (
            format!("/claims/{identity}/release"),
            serde_json::json!({
                "fence": fence,
                "note": "released from kiln-cockpit-gui"
            }),
            format!("Released claim {scope}."),
        ),
        PendingMutation::PromptAttempt {
            attempt_id,
            agent_name,
            message,
        } => (
            format!("/attempts/{attempt_id}/prompt"),
            serde_json::json!({
                "message": message
            }),
            format!("Sent prompt to {agent_name}."),
        ),
        PendingMutation::InterruptAttempt {
            attempt_id,
            agent_name,
        } => (
            format!("/attempts/{attempt_id}/interrupt"),
            serde_json::json!({
                "reason": "kiln-cockpit-gui operator interrupt"
            }),
            format!("Interrupted agent {agent_name}."),
        ),
    };
    let url = format!("{base_url}{prefix}{subpath}");
    client
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Origin", base_url)
        .send_json(payload)
        .map_err(|err| format!("POST {url}: {err}"))?;
    Ok(label)
}

#[derive(Clone, Debug)]
pub struct PaneCaptureResult {
    pub label: String,
    pub text: String,
    pub osc_summary: Option<String>,
}

pub fn capture_pane(
    base_url: &str,
    machine: &str,
    pane_id: &str,
) -> Result<PaneCaptureResult, String> {
    let client = agent();
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}/machines/{machine}/windows/{pane_id}/capture");
    let resp = client
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Origin", base_url)
        .send_json(serde_json::json!({ "lines": 40 }))
        .map_err(|err| format!("POST {url}: {err}"))?;
    let val = resp
        .into_json::<Value>()
        .map_err(|err| format!("decode capture: {err}"))?;
    let text = val
        .get("text")
        .or_else(|| val.get("output"))
        .and_then(Value::as_str)
        .unwrap_or("(empty pane capture)")
        .to_owned();
    let osc_summary = summarize_pane_osc7501(&text);
    Ok(PaneCaptureResult {
        label: format!("{machine}:{pane_id}"),
        text,
        osc_summary,
    })
}

pub fn verify_egglog(payload_json: &str) -> Result<String, String> {
    let parsed: Value =
        serde_json::from_str(payload_json).map_err(|err| format!("Invalid JSON: {err}"))?;
    let client = agent();
    let url = format!("{DEFAULT_REMOTE_URL}/api/verify/egglog");
    let resp = client
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Origin", DEFAULT_REMOTE_URL)
        .send_json(parsed)
        .map_err(|err| format!("POST {url}: {err}"))?;
    let out: Value = resp
        .into_json::<Value>()
        .map_err(|err| format!("decode Egglog receipt: {err}"))?;
    serde_json::to_string_pretty(&out).map_err(|err| format!("format receipt: {err}"))
}
