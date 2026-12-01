//! Thin imperative HTTP + SSE client shell for `kiln-cockpit-gui`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

use crate::core::{
    ApiTokenView, AutoscaleDecisionView, CLAIM_RENEW_MINUTES, CairnChangeDetailView,
    CairnChangeSummaryView, CairnValidationResultView, CockpitSnapshot, ComputeScaleInput,
    DEFAULT_ANSI_CAPTURE_LINES, DEFAULT_LOCAL_URL, DEFAULT_PANE_CAPTURE_LINES, DEFAULT_REMOTE_URL,
    HerdrPaneMeta, LivePolicyView, MergeTrainStatusView, PendingMutation, PrApprovalView,
    ProjectRecordView, ReconcilePlanSummary, RemediationPreview, WatchPollBatch,
    WorkloadIdentityView, api_prefix, build_admit_work_request, build_attempt_prompt_payload,
    build_cairn_archive_request, build_cairn_artifact_request, build_cairn_create_request,
    build_cairn_depend_request, build_cairn_detail_subpath, build_cairn_promote_request,
    build_cairn_validate_request, build_cancel_work_typed, build_compute_scale_payload,
    build_enroll_project_request, build_force_clear_request, build_merge_train_dequeue_request,
    build_merge_train_pause_request, build_merge_train_resume_request,
    build_pane_capture_ansi_subpath, build_pane_capture_subpath, build_promote_work_fleet_typed,
    build_remove_project_request, build_reprioritize_work_typed, build_reset_work_budget_typed,
    build_window_interrupt_request, build_window_keys_typed, build_window_send_typed,
    enrich_work_meta_with_fallbacks, pane_meta_key, parse_approvals_json, parse_attempts_json,
    parse_autoscale_decision_json, parse_cairn_changes_json, parse_cairn_detail_json,
    parse_cairn_validation_json, parse_claims_json, parse_live_policy_json, parse_machines_json,
    parse_merge_train_status_json, parse_projects_json, parse_reconcile_plan_json,
    parse_remediation_plan_json, parse_snapshot_json, parse_tokens_json, parse_watch_poll_batch,
    parse_windows_json, parse_windows_meta_json, parse_work_json, parse_work_meta_and_summary,
    parse_workload_identity_json, resolve_egglog_url, sanitize_bearer_token,
    summarize_pane_osc7501,
};

const HTTP_TIMEOUT: Duration = Duration::from_secs(4);
const BEARER_TOKEN_ENV: &str = "KILN_FLEET_TOKEN";

fn configured_bearer_token() -> Option<String> {
    std::env::var(BEARER_TOKEN_ENV)
        .ok()
        .and_then(|raw| sanitize_bearer_token(&raw))
}

/// Returns `true` when a valid `KILN_FLEET_TOKEN` Bearer credential is configured.
#[must_use]
pub fn has_bearer_token() -> bool {
    configured_bearer_token().is_some()
}

fn apply_auth(req: ureq::Request) -> ureq::Request {
    match configured_bearer_token() {
        Some(token) => req.set("Authorization", &format!("Bearer {token}")),
        None => req,
    }
}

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
    if apply_auth(client.get(&format!("{DEFAULT_LOCAL_URL}/v1/health")))
        .call()
        .is_ok()
    {
        DEFAULT_LOCAL_URL.to_owned()
    } else {
        DEFAULT_REMOTE_URL.to_owned()
    }
}

fn fetch_json(client: &ureq::Agent, url: &str) -> Result<Value, String> {
    let resp = apply_auth(client.get(url))
        .call()
        .map_err(|err| format!("GET {url}: {err}"))?;
    resp.into_json::<Value>()
        .map_err(|err| format!("decode {url}: {err}"))
}

enum GetTextOutcome {
    Ok(String),
    NotFound,
    Err(String),
}

fn fetch_text_with_404(client: &ureq::Agent, url: &str) -> GetTextOutcome {
    match apply_auth(client.get(url)).call() {
        Ok(resp) => match resp.into_string() {
            Ok(body) => GetTextOutcome::Ok(body),
            Err(err) => GetTextOutcome::Err(format!("decode {url}: {err}")),
        },
        Err(ureq::Error::Status(404, _)) => GetTextOutcome::NotFound,
        Err(err) => GetTextOutcome::Err(format!("GET {url}: {err}")),
    }
}

fn post_json_value<T: Serialize>(
    client: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<Value, String> {
    match apply_auth(
        client
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", base_url),
    )
    .send_json(payload)
    {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|err| format!("decode {url}: {err}")),
        Err(ureq::Error::Status(code, resp)) => {
            let detail = resp.into_string().unwrap_or_default();
            if detail.is_empty() {
                Err(format!("POST {url}: HTTP {code}"))
            } else {
                Err(format!("POST {url} (HTTP {code}): {detail}"))
            }
        }
        Err(err) => Err(format!("POST {url}: {err}")),
    }
}

fn post_json<T: Serialize>(
    client: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<(), String> {
    match apply_auth(
        client
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", base_url),
    )
    .send_json(payload)
    {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, resp)) => {
            let detail = resp.into_string().unwrap_or_default();
            if detail.is_empty() {
                Err(format!("POST {url}: HTTP {code}"))
            } else {
                Err(format!("POST {url} (HTTP {code}): {detail}"))
            }
        }
        Err(err) => Err(format!("POST {url}: {err}")),
    }
}

fn fetch_panes_for_machines(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
    machines: &[crate::core::MachineRow],
) -> (Vec<crate::core::PaneRow>, BTreeMap<String, HerdrPaneMeta>) {
    let mut panes = Vec::new();
    let mut pane_meta = BTreeMap::new();
    for m in machines {
        if m.health == "available"
            && let Ok(win_val) = fetch_json(
                client,
                &format!("{base_url}{prefix}/machines/{}/windows", m.name),
            )
        {
            panes.extend(parse_windows_json(&m.name, &win_val));
            for meta in parse_windows_meta_json(&m.name, &win_val) {
                pane_meta.insert(pane_meta_key(&meta.machine, &meta.pane_id), meta);
            }
        }
    }
    (panes, pane_meta)
}

fn fetch_dispatch_status(client: &ureq::Agent, base_url: &str, prefix: &str) -> Option<Value> {
    fetch_json(client, &format!("{base_url}{prefix}/dispatch/status")).ok()
}

fn dispatch_state_from_value(val: Option<&Value>) -> Option<String> {
    val.and_then(|v| v.get("state"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

/// Fetch read-only `GET /v1/reconcile/plan` (or `/api/fleet/reconcile/plan`).
pub fn fetch_reconcile_plan(base_url: &str) -> Result<ReconcilePlanSummary, String> {
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}/reconcile/plan");
    let val = fetch_json(agent(), &url)?;
    parse_reconcile_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected reconcile plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/remediate/plan` remediation preview.
pub fn fetch_remediation_plan(
    base_url: &str,
    payload: Value,
) -> Result<RemediationPreview, String> {
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}/remediate/plan");
    let val = post_json_value(agent(), base_url, &url, &payload)?;
    parse_remediation_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected remediation plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/compute/scale/plan` autoscaling decision.
pub fn fetch_compute_scale_plan(
    base_url: &str,
    payload: Value,
) -> Result<AutoscaleDecisionView, String> {
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}/compute/scale/plan");
    let val = post_json_value(agent(), base_url, &url, &payload)?;
    parse_autoscale_decision_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected compute scale plan payload"))
}

fn fetch_tokens(client: &ureq::Agent, base_url: &str, prefix: &str) -> Option<Vec<ApiTokenView>> {
    fetch_json(client, &format!("{base_url}{prefix}/tokens"))
        .ok()
        .map(|val| parse_tokens_json(&val))
}

fn fetch_approvals(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<Vec<PrApprovalView>> {
    fetch_json(client, &format!("{base_url}{prefix}/approvals"))
        .ok()
        .map(|val| parse_approvals_json(&val))
}

fn fetch_merge_train_status(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<MergeTrainStatusView> {
    fetch_json(client, &format!("{base_url}{prefix}/merge-train/status"))
        .ok()
        .and_then(|val| parse_merge_train_status_json(&val))
}

fn fetch_workload_identity(client: &ureq::Agent, base_url: &str) -> Option<WorkloadIdentityView> {
    let discovery = fetch_json(
        client,
        &format!("{base_url}/.well-known/openid-configuration"),
    )
    .ok()?;
    let jwks = fetch_json(client, &format!("{base_url}/.well-known/jwks.json")).ok()?;
    parse_workload_identity_json(&discovery, &jwks)
}

fn fetch_projects(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<Vec<ProjectRecordView>> {
    fetch_json(client, &format!("{base_url}{prefix}/projects"))
        .ok()
        .map(|val| parse_projects_json(&val))
}

fn fetch_cairn_changes(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<Vec<CairnChangeSummaryView>> {
    fetch_json(
        client,
        &format!("{base_url}{prefix}/cairn/changes?include_archived=true"),
    )
    .ok()
    .map(|val| parse_cairn_changes_json(&val))
}

/// Fetch full Cairn change artifacts and task checklist from `GET {prefix}/cairn/detail`.
pub fn fetch_cairn_detail(
    base_url: &str,
    repository: &str,
    change_id: &str,
    archived: bool,
) -> Result<CairnChangeDetailView, String> {
    let subpath = build_cairn_detail_subpath(repository, change_id, archived)?;
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}{subpath}");
    let val = fetch_json(agent(), &url)?;
    parse_cairn_detail_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected Cairn detail payload"))
}

/// Poll `GET /v1/watch?since=<rv>` (or `/api/fleet/watch?since=<rv>`),
/// surfacing `410 Gone` (and `400` stale/ahead cursor) as `WatchPollBatch { resync_required: true, .. }`.
pub fn poll_watch(base_url: &str, since_rv: u64) -> Result<WatchPollBatch, String> {
    let client = agent();
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}/watch?since={since_rv}");
    match apply_auth(client.get(&url)).call() {
        Ok(resp) => {
            let body = resp
                .into_string()
                .map_err(|err| format!("decode {url}: {err}"))?;
            parse_watch_poll_batch(&body)
                .ok_or_else(|| format!("decode {url}: malformed watch payload"))
        }
        Err(ureq::Error::Status(410 | 400, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Ok(parse_watch_poll_batch(&body).unwrap_or(WatchPollBatch {
                head_rv: 0,
                bookmark_rv: 0,
                events: Vec::new(),
                resync_required: true,
            }))
        }
        Err(err) => Err(format!("GET {url}: {err}")),
    }
}

#[derive(Clone, Debug)]
pub enum WatchStepOutcome {
    Batch(WatchPollBatch),
    Resynced {
        reason: String,
        snapshot: Box<CockpitSnapshot>,
    },
}

/// Poll `/v1/watch?since=<rv>` and return the incremental [`WatchPollBatch`] directly
/// for in-place application, falling back to a full `/v1/snapshot` fetch only on
/// `410 Gone` / `resync_required` / stale RV or transport error.
#[must_use]
pub fn poll_watch_or_resync(base_url: &str, current_rv: u64) -> WatchStepOutcome {
    if current_rv == 0 {
        return WatchStepOutcome::Resynced {
            reason: "initial snapshot sync".to_owned(),
            snapshot: Box::new(fetch_snapshot(base_url)),
        };
    }
    match poll_watch(base_url, current_rv) {
        Ok(batch) if !batch.resync_required => WatchStepOutcome::Batch(batch),
        Ok(_) => WatchStepOutcome::Resynced {
            reason: "410 resync_required".to_owned(),
            snapshot: Box::new(fetch_snapshot(base_url)),
        },
        Err(err) => WatchStepOutcome::Resynced {
            reason: format!("watch fallback: {err}"),
            snapshot: Box::new(fetch_snapshot(base_url)),
        },
    }
}

fn fetch_legacy_snapshot(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
    now_ms: u64,
) -> CockpitSnapshot {
    let machines_res = fetch_json(client, &format!("{base_url}{prefix}/machines"));
    let claims_res = fetch_json(client, &format!("{base_url}{prefix}/claims"));
    let work_res = fetch_json(client, &format!("{base_url}{prefix}/work"));
    let attempts_res = fetch_json(client, &format!("{base_url}{prefix}/attempts"));
    let dispatch_val = fetch_dispatch_status(client, base_url, prefix);
    let dispatch_state =
        dispatch_state_from_value(dispatch_val.as_ref()).unwrap_or_else(|| "unknown".to_owned());
    let reconcile_plan = fetch_reconcile_plan(base_url).ok();
    let tokens = fetch_tokens(client, base_url, prefix).unwrap_or_default();
    let approvals = fetch_approvals(client, base_url, prefix).unwrap_or_default();
    let merge_train = fetch_merge_train_status(client, base_url, prefix);
    let workload_identity = fetch_workload_identity(client, base_url);
    let projects = fetch_projects(client, base_url, prefix).unwrap_or_default();
    let cairn_changes = fetch_cairn_changes(client, base_url, prefix).unwrap_or_default();

    match machines_res {
        Ok(machines_val) => {
            let machines = parse_machines_json(&machines_val);
            let claims = claims_res
                .as_ref()
                .map(parse_claims_json)
                .unwrap_or_default();
            let work = work_res.as_ref().map(parse_work_json).unwrap_or_default();
            let (mut work_meta, work_summary) = work_res
                .as_ref()
                .map(parse_work_meta_and_summary)
                .unwrap_or_default();
            enrich_work_meta_with_fallbacks(
                &work,
                &mut work_meta,
                attempts_res.as_ref().ok(),
                dispatch_val.as_ref(),
            );
            let attempts = attempts_res
                .as_ref()
                .map(parse_attempts_json)
                .unwrap_or_default();
            let (panes, pane_meta) = fetch_panes_for_machines(client, base_url, prefix, &machines);
            CockpitSnapshot {
                machines,
                claims,
                work,
                work_meta,
                work_summary,
                attempts,
                panes,
                pane_meta,
                dispatch_state,
                error: None,
                observed_at_ms: now_ms,
                head_rv: 0,
                finalizers: Vec::new(),
                finalizer_pending_keys: Default::default(),
                reconcile_plan,
                tokens,
                approvals,
                merge_train,
                workload_identity,
                projects,
                cairn_changes,
            }
        }
        Err(err) => CockpitSnapshot {
            dispatch_state: "unreachable".to_owned(),
            error: Some(err),
            ..CockpitSnapshot::default()
        },
    }
}

#[must_use]
pub fn fetch_snapshot(base_url: &str) -> CockpitSnapshot {
    let client = agent();
    let prefix = api_prefix(base_url);
    let now_ms = unix_now_ms();
    let snap_url = format!("{base_url}{prefix}/snapshot");

    match fetch_text_with_404(client, &snap_url) {
        GetTextOutcome::Ok(raw) => {
            if let Some(mut snap) = parse_snapshot_json(&raw, now_ms) {
                let dispatch_val = fetch_dispatch_status(client, base_url, prefix);
                if let Some(dispatch) = dispatch_state_from_value(dispatch_val.as_ref()) {
                    snap.dispatch_state = dispatch;
                }
                enrich_work_meta_with_fallbacks(
                    &snap.work,
                    &mut snap.work_meta,
                    None,
                    dispatch_val.as_ref(),
                );
                let (panes, pane_meta) =
                    fetch_panes_for_machines(client, base_url, prefix, &snap.machines);
                snap.panes = panes;
                snap.pane_meta = pane_meta;
                snap.reconcile_plan = fetch_reconcile_plan(base_url).ok();
                if let Some(tokens) = fetch_tokens(client, base_url, prefix) {
                    snap.tokens = tokens;
                }
                if let Some(approvals) = fetch_approvals(client, base_url, prefix) {
                    snap.approvals = approvals;
                }
                if let Some(merge_train) = fetch_merge_train_status(client, base_url, prefix) {
                    snap.merge_train = Some(merge_train);
                }
                snap.workload_identity = fetch_workload_identity(client, base_url);
                if let Some(projects) = fetch_projects(client, base_url, prefix) {
                    snap.projects = projects;
                }
                if let Some(cairn_changes) = fetch_cairn_changes(client, base_url, prefix) {
                    snap.cairn_changes = cairn_changes;
                }
                snap
            } else {
                fetch_legacy_snapshot(client, base_url, prefix, now_ms)
            }
        }
        GetTextOutcome::NotFound => fetch_legacy_snapshot(client, base_url, prefix, now_ms),
        GetTextOutcome::Err(err) => CockpitSnapshot {
            dispatch_state: "unreachable".to_owned(),
            error: Some(err),
            ..CockpitSnapshot::default()
        },
    }
}

/// Probe the live `/api/events` SSE stream on `base_url` and return `Ok(true)`
/// once one live SSE event frame arrives (used by the SSE push listener).
pub fn wait_next_sse_event(base_url: &str) -> Result<String, String> {
    let url = format!("{base_url}/api/events");
    let resp = apply_auth(sse_agent().get(&url).set("Accept", "text/event-stream"))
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

pub fn cordon_machine(base_url: &str, machine: &str, reason: &str) -> Result<String, String> {
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}/machines/{machine}/cordon");
    post_json(
        agent(),
        base_url,
        &url,
        &serde_json::json!({ "reason": reason }),
    )?;
    Ok(format!("Cordoned host {machine}."))
}

pub fn uncordon_machine(base_url: &str, machine: &str) -> Result<String, String> {
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}/machines/{machine}/uncordon");
    post_json(agent(), base_url, &url, &serde_json::json!({}))?;
    Ok(format!("Uncordoned host {machine}."))
}

pub fn force_clear_finalizer(
    base_url: &str,
    attempt_id: &str,
    key: &str,
    reason: &str,
) -> Result<String, String> {
    let (subpath, payload) = build_force_clear_request(attempt_id, key, reason)?;
    let prefix = api_prefix(base_url);
    let url = format!("{base_url}{prefix}{subpath}");
    post_json(agent(), base_url, &url, &payload)?;
    Ok(format!(
        "Force-cleared finalizer '{key}' on attempt {attempt_id}."
    ))
}

#[derive(Clone, Debug)]
pub struct MutationOutcome {
    pub message: String,
    pub live_policy: Option<LivePolicyView>,
    pub autoscale_decision: Option<AutoscaleDecisionView>,
    pub cairn_validation: Option<CairnValidationResultView>,
}

impl MutationOutcome {
    fn text(message: String) -> Self {
        Self {
            message,
            live_policy: None,
            autoscale_decision: None,
            cairn_validation: None,
        }
    }
}

pub fn execute_mutation(
    base_url: &str,
    mutation: &PendingMutation,
) -> Result<MutationOutcome, String> {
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
        PendingMutation::CordonMachine {
            machine,
            cordon,
            reason,
        } => {
            let msg = if *cordon {
                cordon_machine(base_url, machine, reason)?
            } else {
                uncordon_machine(base_url, machine)?
            };
            return Ok(MutationOutcome::text(msg));
        }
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
        PendingMutation::ForceClearFinalizer {
            attempt_id,
            key,
            reason,
        } => {
            let msg = force_clear_finalizer(base_url, attempt_id, key, reason)?;
            return Ok(MutationOutcome::text(msg));
        }
        PendingMutation::PromptAttempt {
            attempt_id,
            agent_name,
            message,
        } => {
            let prompt_body = build_attempt_prompt_payload(message)?;
            (
                format!("/attempts/{attempt_id}/prompt"),
                prompt_body,
                format!("Sent prompt to {agent_name}."),
            )
        }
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
        PendingMutation::RevokeToken { token_id } => (
            format!("/tokens/{token_id}/revoke"),
            serde_json::json!({}),
            format!("Revoked API token {token_id}."),
        ),
        PendingMutation::DecidePrApproval {
            approval_id,
            expected_candidate_id,
            approve,
            reason,
        } => {
            let mut body = serde_json::json!({
                "expected_candidate_id": expected_candidate_id,
                "approve": approve,
            });
            if let Some(trimmed) = reason.as_deref().map(str::trim).filter(|s| !s.is_empty())
                && let Some(map) = body.as_object_mut()
            {
                map.insert("reason".to_owned(), Value::String(trimmed.to_owned()));
            }
            let label = if *approve {
                format!("Approved PR gate {approval_id}.")
            } else {
                format!("Rejected PR gate {approval_id}.")
            };
            (format!("/approvals/{approval_id}/approve"), body, label)
        }
        PendingMutation::ReloadConfig {
            machine_slot,
            autonomous_reconcile,
            auto_remediate,
            reload_from_disk,
        } => {
            let mut body = serde_json::Map::new();
            if *reload_from_disk {
                body.insert("reload_from_disk".to_owned(), Value::Bool(true));
            }
            if let Some((machine, max_slots)) = machine_slot {
                body.insert(
                    "machine_slots".to_owned(),
                    serde_json::json!([{ "machine": machine, "max_slots": max_slots }]),
                );
            }
            if let Some(enabled) = autonomous_reconcile {
                body.insert("autonomous_reconcile".to_owned(), Value::Bool(*enabled));
            }
            if let Some(enabled) = auto_remediate {
                body.insert("auto_remediate".to_owned(), Value::Bool(*enabled));
            }
            let url = format!("{base_url}{prefix}/config/reload");
            let val = post_json_value(client, base_url, &url, &Value::Object(body))?;
            let live_policy = parse_live_policy_json(&val);
            let message = match &live_policy {
                Some(policy) => format!(
                    "Live policy reloaded (gen {}, autonomous_reconcile={}, auto_remediate={}, overrides={}).",
                    policy.generation,
                    policy.autonomous_reconcile,
                    policy.auto_remediate,
                    policy.machine_slot_overrides.len(),
                ),
                None => "Live policy reloaded.".to_owned(),
            };
            return Ok(MutationOutcome {
                message,
                live_policy,
                autoscale_decision: None,
                cairn_validation: None,
            });
        }
        PendingMutation::ApplyRemediation {
            repository,
            branch,
            revision,
            candidate_id,
            gate_name,
            error_summary,
        } => {
            let source = if gate_name.trim().is_empty() {
                serde_json::json!({ "kind": "nix_eval" })
            } else {
                serde_json::json!({ "kind": "check_gate", "gate_name": gate_name.trim() })
            };
            let payload = serde_json::json!({
                "report": {
                    "repository": repository,
                    "branch": branch,
                    "revision": revision,
                    "candidate_id": candidate_id,
                    "source": source,
                    "error_summary": error_summary,
                }
            });
            let url = format!("{base_url}{prefix}/remediate/apply");
            let val = post_json_value(client, base_url, &url, &payload)?;
            let enqueued = val
                .get("enqueued")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let message = if enqueued {
                let attempt_key = val
                    .get("attempt_key")
                    .and_then(Value::as_str)
                    .unwrap_or("enqueued");
                format!("Remediation enqueued ({attempt_key}).")
            } else if let Some(preview) = parse_remediation_plan_json(&val) {
                format!(
                    "Remediation {}: {} ({})",
                    preview.action, preview.reason, preview.fingerprint
                )
            } else {
                "Remediation apply processed.".to_owned()
            };
            return Ok(MutationOutcome::text(message));
        }
        PendingMutation::ApplyComputeScale {
            pool_id,
            provider,
            min_workers,
            max_workers,
            queue_depth,
            active_workers,
            idle_workers,
            pressure_permille,
        } => {
            let payload = build_compute_scale_payload(&ComputeScaleInput {
                pool_id,
                provider,
                min_workers: *min_workers,
                max_workers: *max_workers,
                queue_depth: *queue_depth,
                active_workers: *active_workers,
                idle_workers: *idle_workers,
                pressure_permille: *pressure_permille,
            });
            let url = format!("{base_url}{prefix}/compute/scale/apply");
            let val = post_json_value(client, base_url, &url, &payload)?;
            let autoscale_decision = parse_autoscale_decision_json(&val);
            let applied = val
                .pointer("/report/applied")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let provisioned = val
                .pointer("/report/provisioned")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let retired = val
                .pointer("/report/retired")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let message = match &autoscale_decision {
                Some(dec) if applied => format!(
                    "Compute scale applied on {} ({}: {} -> {}, +{} / -{} workers).",
                    dec.pool_id,
                    dec.action,
                    dec.current_workers,
                    dec.target_workers,
                    provisioned,
                    retired,
                ),
                Some(dec) => format!(
                    "Compute scale {} on {} (no provisioner change): {}",
                    dec.action, dec.pool_id, dec.reason
                ),
                None => format!(
                    "Compute scale apply complete on {pool_id} (applied={applied}, +{provisioned}/-{retired})."
                ),
            };
            return Ok(MutationOutcome {
                message,
                live_policy: None,
                autoscale_decision,
                cairn_validation: None,
            });
        }
        PendingMutation::MergeTrainPause { pause } => {
            if *pause {
                let req = build_merge_train_pause_request(
                    Some("brittonr"),
                    Some("paused from kiln-cockpit-gui"),
                );
                let url = format!("{base_url}{prefix}/merge-train/pause");
                post_json(client, base_url, &url, &req)?;
                return Ok(MutationOutcome::text("Merge train paused.".to_owned()));
            }
            let req = build_merge_train_resume_request(Some("brittonr"));
            let url = format!("{base_url}{prefix}/merge-train/resume");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text("Merge train resumed.".to_owned()));
        }
        PendingMutation::MergeTrainDequeue { pr_number } => {
            let req = build_merge_train_dequeue_request(
                *pr_number,
                None,
                Some("dequeued from kiln-cockpit-gui"),
            );
            let url = format!("{base_url}{prefix}/merge-train/dequeue");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Dequeued PR #{pr_number} from merge train."
            )));
        }
        PendingMutation::AdmitWork {
            repository,
            title,
            requested_outcome,
            priority,
            permitted_paths,
            interactive,
            budget_attempts,
        } => {
            let req = build_admit_work_request(
                repository,
                title,
                requested_outcome,
                *priority,
                permitted_paths,
                *interactive,
                *budget_attempts,
            )?;
            let url = format!("{base_url}{prefix}/work/admit");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Admitted work '{title}' on {repository} (P{priority})."
            )));
        }
        PendingMutation::ReprioritizeWork {
            work_id,
            title,
            priority,
        } => {
            let (path, req) = build_reprioritize_work_typed(work_id, *priority)?;
            let url = format!("{base_url}{prefix}{path}");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Reprioritized '{title}' to P{priority}."
            )));
        }
        PendingMutation::ResetWorkBudget {
            work_id,
            title,
            add_attempts,
        } => {
            let (path, req) = build_reset_work_budget_typed(work_id, *add_attempts)?;
            let url = format!("{base_url}{prefix}{path}");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Added +{add_attempts} attempts to '{title}' budget."
            )));
        }
        PendingMutation::PromoteWorkFleet {
            work_id,
            title,
            interactive,
        } => {
            let (path, req) = build_promote_work_fleet_typed(work_id, *interactive)?;
            let url = format!("{base_url}{prefix}{path}");
            post_json(client, base_url, &url, &req)?;
            let label = if *interactive {
                format!("Promoted '{title}' to Fleet interactive dispatch.")
            } else {
                format!("Moved '{title}' to Lattice batch dispatch.")
            };
            return Ok(MutationOutcome::text(label));
        }
        PendingMutation::CancelWork {
            work_id,
            title,
            reason,
        } => {
            let (path, req) = build_cancel_work_typed(work_id, reason)?;
            let url = format!("{base_url}{prefix}{path}");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!("Cancelled work '{title}'.")));
        }
        PendingMutation::SendWindowText {
            machine,
            pane_id,
            text,
        } => {
            let (path, req) = build_window_send_typed(machine, pane_id, text)?;
            let url = format!("{base_url}{prefix}{path}");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Sent text to {machine}:{pane_id}."
            )));
        }
        PendingMutation::SendWindowKeys {
            machine,
            pane_id,
            keys,
        } => {
            let (path, req) = build_window_keys_typed(machine, pane_id, keys)?;
            let url = format!("{base_url}{prefix}{path}");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Sent keys [{}] to {machine}:{pane_id}.",
                keys.join(" ")
            )));
        }
        PendingMutation::InterruptWindow { machine, pane_id } => {
            let (path, body) = build_window_interrupt_request(machine, pane_id)?;
            (path, body, format!("Interrupted {machine}:{pane_id}."))
        }
        PendingMutation::EnrollProject {
            repository,
            project,
            checkout,
            mode,
        } => {
            let req = build_enroll_project_request(repository, project, checkout.as_deref(), mode)?;
            let url = format!("{base_url}{prefix}/projects/enroll");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Enrolled project '{project}' ({repository}, {mode})."
            )));
        }
        PendingMutation::RemoveProject {
            repository,
            cancel_queued_work,
        } => {
            let req = build_remove_project_request(repository, *cancel_queued_work)?;
            let url = format!("{base_url}{prefix}/projects/remove");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Removed dynamic project '{repository}'."
            )));
        }
        PendingMutation::CairnCreate {
            repository,
            change_id,
            request,
            domain,
        } => {
            let req =
                build_cairn_create_request(repository, change_id, request, domain.as_deref())?;
            let url = format!("{base_url}{prefix}/cairn/create");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Scaffolded Cairn change '{change_id}' on {repository}."
            )));
        }
        PendingMutation::CairnUpdateArtifact {
            repository,
            change_id,
            artifact,
            content,
        } => {
            let req = build_cairn_artifact_request(repository, change_id, artifact, content)?;
            let url = format!("{base_url}{prefix}/cairn/artifact");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Saved Cairn '{artifact}.md' on {repository} ({change_id})."
            )));
        }
        PendingMutation::CairnValidate {
            repository,
            change_id,
        } => {
            let req = build_cairn_validate_request(repository, change_id)?;
            let url = format!("{base_url}{prefix}/cairn/validate");
            let val = post_json_value(client, base_url, &url, &req)?;
            let validation = parse_cairn_validation_json(&val);
            let message = match &validation {
                Some(res) if res.passed => format!(
                    "Cairn gates PASSED for '{}' ({}, {}/{} tasks).",
                    res.change_id, res.stage, res.task_done, res.task_total
                ),
                Some(res) => format!(
                    "Cairn gates FAILED for '{}': {} error(s), {} warning(s).",
                    res.change_id,
                    res.errors.len(),
                    res.warnings.len()
                ),
                None => format!("Validated Cairn change '{change_id}' on {repository}."),
            };
            return Ok(MutationOutcome {
                message,
                live_policy: None,
                autoscale_decision: None,
                cairn_validation: validation,
            });
        }
        PendingMutation::CairnDepend {
            repository,
            change_id,
            dependency,
            action,
        } => {
            let req = build_cairn_depend_request(repository, change_id, dependency, action)?;
            let url = format!("{base_url}{prefix}/cairn/depend");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "{} dependency '{dependency}' on {repository} ({change_id}).",
                if action == "add" { "Added" } else { "Removed" }
            )));
        }
        PendingMutation::CairnPromote {
            repository,
            change_id,
            priority,
            interactive,
            permitted_paths,
            budget_attempts,
        } => {
            let req = build_cairn_promote_request(
                repository,
                change_id,
                *priority,
                *interactive,
                permitted_paths,
                *budget_attempts,
            )?;
            let url = format!("{base_url}{prefix}/cairn/promote");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Promoted Cairn change '{change_id}' on {repository} to work queue (P{priority})."
            )));
        }
        PendingMutation::CairnArchive {
            repository,
            change_id,
            reason,
        } => {
            let req = build_cairn_archive_request(repository, change_id, reason.as_deref())?;
            let url = format!("{base_url}{prefix}/cairn/archive");
            post_json(client, base_url, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Archived Cairn change '{change_id}' on {repository}."
            )));
        }
    };
    let url = format!("{base_url}{prefix}{subpath}");
    post_json(client, base_url, &url, &payload)?;
    Ok(MutationOutcome::text(label))
}

enum PostJsonFallbackOutcome {
    Ok(Value),
    Unsupported,
    Err(String),
}

fn post_json_value_allow_400_404(
    client: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: Value,
) -> PostJsonFallbackOutcome {
    match apply_auth(
        client
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", base_url),
    )
    .send_json(payload)
    {
        Ok(resp) => match resp.into_json::<Value>() {
            Ok(val) => PostJsonFallbackOutcome::Ok(val),
            Err(err) => PostJsonFallbackOutcome::Err(format!("decode {url}: {err}")),
        },
        Err(ureq::Error::Status(400 | 404, _)) => PostJsonFallbackOutcome::Unsupported,
        Err(ureq::Error::Status(code, resp)) => {
            let detail = resp.into_string().unwrap_or_default();
            if detail.is_empty() {
                PostJsonFallbackOutcome::Err(format!("POST {url}: HTTP {code}"))
            } else {
                PostJsonFallbackOutcome::Err(format!("POST {url} (HTTP {code}): {detail}"))
            }
        }
        Err(err) => PostJsonFallbackOutcome::Err(format!("POST {url}: {err}")),
    }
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

pub fn capture_pane(
    base_url: &str,
    machine: &str,
    pane_id: &str,
) -> Result<PaneCaptureResult, String> {
    let client = agent();
    let prefix = api_prefix(base_url);
    let ansi_subpath =
        build_pane_capture_ansi_subpath(machine, pane_id, DEFAULT_ANSI_CAPTURE_LINES)?;
    let ansi_url = format!("{base_url}{prefix}{ansi_subpath}");

    let (val, used_ansi_request) =
        match post_json_value_allow_400_404(client, base_url, &ansi_url, serde_json::json!({})) {
            PostJsonFallbackOutcome::Ok(val) => (val, true),
            PostJsonFallbackOutcome::Unsupported => {
                let legacy_subpath =
                    build_pane_capture_subpath(machine, pane_id, DEFAULT_PANE_CAPTURE_LINES)?;
                let legacy_url = format!("{base_url}{prefix}{legacy_subpath}");
                let val = post_json_value(client, base_url, &legacy_url, &serde_json::json!({}))?;
                (val, false)
            }
            PostJsonFallbackOutcome::Err(err) => return Err(err),
        };

    let raw_payload = val
        .get("ansi")
        .or_else(|| val.get("text"))
        .or_else(|| val.get("output"))
        .and_then(Value::as_str);

    // Extract OSC 7501 directly on the raw ANSI payload BEFORE any escape stripping.
    let osc_summary = raw_payload.and_then(summarize_pane_osc7501);
    let text = raw_payload.unwrap_or("(empty pane capture)").to_owned();
    let columns = val
        .get("columns")
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok());
    let rows = val
        .get("rows")
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok());
    let truncated = val
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let format = val
        .get("format")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            if used_ansi_request || val.get("ansi").is_some() {
                "ansi".to_owned()
            } else {
                "text".to_owned()
            }
        });

    Ok(PaneCaptureResult {
        label: format!("{machine}:{pane_id}"),
        machine: machine.to_owned(),
        pane_id: pane_id.to_owned(),
        text,
        osc_summary,
        columns,
        rows,
        truncated,
        format,
    })
}

pub fn verify_egglog(base_url: &str, payload_json: &str) -> Result<String, String> {
    let parsed: Value =
        serde_json::from_str(payload_json).map_err(|err| format!("Invalid JSON: {err}"))?;
    let client = agent();
    let url = resolve_egglog_url(base_url);
    let origin = url
        .strip_suffix("/api/verify/egglog")
        .unwrap_or(DEFAULT_REMOTE_URL);
    let out = post_json_value(client, origin, &url, &parsed)?;
    serde_json::to_string_pretty(&out).map_err(|err| format!("format receipt: {err}"))
}
