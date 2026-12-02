//! Thin imperative HTTP + SSE client shell for `kiln-cockpit-gui`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kiln_fleet_core::wire_types::{
    CallerWhoamiDto, FairnessStatusDto, HcConnectionProfileDto, HcConnectionRegisterRequest,
    HcConnectionRemoveRequest, HcConnectionsListResponse, PaneControlStateDto, PresenceEntryDto,
    PresenceHeartbeatRequest, ProjectsSyncCairnsResponse, RenewSessionResponse,
    SlurmCairnDagLaunchRequest, SlurmCairnDagLaunchResponse, SlurmClusterStatusDto,
    SlurmJobSummaryDto, SlurmSubmitRequest,
};
use serde::Serialize;
use serde_json::Value;

use crate::core::{
    ApiTokenView, AutoscaleDecisionView, CairnChangeDetailView, CairnChangeSummaryView,
    CairnValidationResultView, CockpitSnapshot, ComputeScaleInput, ConflictBanner,
    DEFAULT_ANSI_CAPTURE_LINES, DEFAULT_LOCAL_URL, DEFAULT_PANE_CAPTURE_LINES, DEFAULT_REMOTE_URL,
    DEFAULT_STREAM_HISTORY_LINES, EtagCache, FetchOutcome, HC_ALL_CONNECTION_ID, HerdrPaneMeta,
    LivePolicyView, MergeTrainStatusView, PaneRow, PendingMutation, PrApprovalView,
    ProjectRecordView, ReconcilePlanSummary, RemediationPreview, VerifiedEgglogRemoteProof,
    VerifiedFinalizerForceClear, VerifiedHcConnectionRegister, VerifiedHcConnectionRemove,
    VerifiedMachinePause, VerifiedMachineResume, VerifiedMergeTrainEnqueue,
    VerifiedMergeTrainFlush, VerifiedMergeTrainReorder, VerifiedPaneControlAcquire,
    VerifiedPaneControlRelease, VerifiedProjectsSyncCairns, VerifiedSessionRenew,
    VerifiedSlurmCairnDagLaunch, VerifiedSlurmCairnDagPlan, VerifiedSlurmCancel,
    VerifiedSlurmSubmit, WatchPollBatch, WorkItemMeta, WorkQueueSummary, WorkRow,
    WorkloadIdentityView, abbreviate_id, api_prefix, build_admit_work_request,
    build_attempt_interrupt_request, build_attempt_prompt_request, build_cairn_archive_request,
    build_cairn_artifact_request_cas, build_cairn_create_request, build_cairn_depend_request,
    build_cairn_detail_subpath, build_cairn_promote_request, build_cairn_validate_request,
    build_cancel_work_typed, build_compute_scale_payload, build_decide_pr_approval_request,
    build_drain_machine_request, build_enroll_project_request_cas, build_force_clear_request,
    build_machine_windows_subpath, build_merge_train_dequeue_request,
    build_merge_train_enqueue_payload, build_merge_train_flush_request,
    build_merge_train_pause_request, build_merge_train_reorder_payload,
    build_merge_train_resume_request, build_pane_capture_ansi_subpath_for_connection,
    build_pane_capture_subpath_for_connection, build_pane_control_acquire_request,
    build_pane_control_release_request, build_pane_control_subpath,
    build_pane_stream_subpath_for_connection, build_pause_machine_request,
    build_projects_sync_cairns_request, build_promote_work_fleet_typed,
    build_release_claim_request, build_reload_config_payload, build_remediate_apply_payload,
    build_remove_project_request_cas, build_renew_claim_request, build_renew_session_request,
    build_reprioritize_work_typed_cas, build_reset_work_budget_typed, build_resume_machine_request,
    build_revoke_token_request, build_slurm_cancel_request, build_slurm_job_detail_subpath,
    build_window_interrupt_request_for_connection, build_window_keys_typed_for_connection,
    build_window_send_typed_for_connection, build_windows_list_subpath,
    check_claim_mutation_outcome, classify_conflict_response, compute_provider_wire_str,
    enrich_work_meta_with_fallbacks, extract_origin, format_http_status_error,
    format_renew_claim_notice, format_renew_session_notice, format_slurm_cairn_dag_launch_notice,
    format_transport_error_message, normalize_base_url, pane_meta_key, parse_approvals_json,
    parse_attempts_json, parse_autoscale_decision_json, parse_bulk_windows_json,
    parse_cairn_changes_json, parse_cairn_detail_json, parse_cairn_validation_json,
    parse_claim_meta_json, parse_claims_json, parse_fairness_status_json,
    parse_hc_connection_profile_json, parse_hc_connections_json, parse_live_policy_json,
    parse_machines_json, parse_merge_train_status_json, parse_pane_control_state_json,
    parse_presence_list_json, parse_projects_json, parse_projects_sync_cairns_response_json,
    parse_reconcile_plan_json, parse_remediation_plan_json, parse_renew_claim_bumped_fence,
    parse_renew_session_response_json, parse_slurm_cairn_dag_launch_response_json,
    parse_slurm_job_detail_json, parse_slurm_job_summary_json, parse_slurm_status_json,
    parse_snapshot_json, parse_tokens_json, parse_watch_poll_batch, parse_whoami_json,
    parse_windows_json, parse_windows_meta_json, parse_work_json, parse_work_meta_and_summary,
    parse_workload_identity_json, resolve_egglog_url, sanitize_bearer_token,
    summarize_pane_osc7501, synthetic_all_hc_connections_response, validate_compute_scale_input,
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

/// Formatted `Authorization: Bearer <token>` header value when `KILN_FLEET_TOKEN` is set.
#[must_use]
pub fn auth_header_value() -> Option<String> {
    configured_bearer_token().map(|token| format!("Bearer {token}"))
}

fn apply_auth(req: ureq::Request) -> ureq::Request {
    match auth_header_value() {
        Some(value) => req.set("Authorization", &value),
        None => req,
    }
}

fn etag_cache() -> &'static Mutex<EtagCache> {
    static CACHE: OnceLock<Mutex<EtagCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(EtagCache::new()))
}

/// Clear all cached HTTP `ETag`s (e.g. on endpoint switch or manual reload).
pub fn clear_etag_cache() {
    if let Ok(mut guard) = etag_cache().lock() {
        guard.clear();
    }
}

fn cached_etag_for(url: &str) -> Option<String> {
    etag_cache()
        .lock()
        .ok()
        .and_then(|guard| guard.get(url).map(ToOwned::to_owned))
}

fn store_etag_for(url: &str, etag: &str) {
    if let Ok(mut guard) = etag_cache().lock() {
        guard.record(url, etag);
    }
}

fn endpoint_url(base_url: &str, subpath: &str) -> String {
    let base = normalize_base_url(base_url);
    let prefix = api_prefix(base);
    format!("{base}{prefix}{subpath}")
}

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
    let subpath = build_pane_stream_subpath_for_connection(
        machine,
        pane_id,
        DEFAULT_STREAM_HISTORY_LINES,
        observe,
        connection,
    )
    .ok()?;
    Some(endpoint_url(base_url, &subpath))
}

/// Typed mutation error distinguishing HTTP `409 Conflict` from general failures.
#[derive(Clone, Debug)]
pub enum MutationError {
    Conflict(ConflictBanner),
    Message(String),
}

impl MutationError {
    #[must_use]
    pub fn into_message(self) -> String {
        match self {
            Self::Conflict(banner) => format!("{}: {}", banner.title, banner.detail),
            Self::Message(msg) => msg,
        }
    }
}

impl From<String> for MutationError {
    fn from(value: String) -> Self {
        Self::Message(value)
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

fn format_ureq_error(method: &str, url: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            format_http_status_error(method, url, code, &body)
        }
        ureq::Error::Transport(transport) => {
            format_transport_error_message(method, url, &transport.to_string())
        }
    }
}

fn fetch_json(client: &ureq::Agent, url: &str) -> Result<Value, String> {
    let resp = apply_auth(client.get(url))
        .call()
        .map_err(|err| format_ureq_error("GET", url, err))?;
    resp.into_json::<Value>()
        .map_err(|err| format!("decode {url}: {err}"))
}

enum ConditionalGetError {
    NotFound,
    Other(String),
}

fn fetch_text_conditional(
    client: &ureq::Agent,
    url: &str,
) -> Result<FetchOutcome<String>, ConditionalGetError> {
    let mut req = apply_auth(client.get(url));
    if let Some(etag) = cached_etag_for(url) {
        req = req.set("If-None-Match", &etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                store_etag_for(url, etag);
            }
            if resp.status() == 304 {
                return Ok(FetchOutcome::NotModified);
            }
            resp.into_string()
                .map(FetchOutcome::Modified)
                .map_err(|err| ConditionalGetError::Other(format!("decode {url}: {err}")))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                store_etag_for(url, etag);
            }
            Ok(FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Err(ConditionalGetError::NotFound),
        Err(err) => Err(ConditionalGetError::Other(format_ureq_error(
            "GET", url, err,
        ))),
    }
}

fn fetch_json_conditional(
    client: &ureq::Agent,
    url: &str,
) -> Result<FetchOutcome<Value>, ConditionalGetError> {
    let mut req = apply_auth(client.get(url));
    if let Some(etag) = cached_etag_for(url) {
        req = req.set("If-None-Match", &etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                store_etag_for(url, etag);
            }
            if resp.status() == 304 {
                return Ok(FetchOutcome::NotModified);
            }
            resp.into_json::<Value>()
                .map(FetchOutcome::Modified)
                .map_err(|err| ConditionalGetError::Other(format!("decode {url}: {err}")))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                store_etag_for(url, etag);
            }
            Ok(FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Err(ConditionalGetError::NotFound),
        Err(err) => Err(ConditionalGetError::Other(format_ureq_error(
            "GET", url, err,
        ))),
    }
}

fn map_post_status_error(url: &str, code: u16, resp: ureq::Response) -> MutationError {
    let detail = resp.into_string().unwrap_or_default();
    if let Some(banner) = classify_conflict_response(code, &detail) {
        return MutationError::Conflict(banner);
    }
    MutationError::Message(format_http_status_error("POST", url, code, &detail))
}

fn post_json_value<T: Serialize>(
    client: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<Value, MutationError> {
    let origin = extract_origin(base_url);
    match apply_auth(
        client
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", &origin),
    )
    .send_json(payload)
    {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|err| MutationError::Message(format!("decode {url}: {err}"))),
        Err(ureq::Error::Status(code, resp)) => Err(map_post_status_error(url, code, resp)),
        Err(err) => Err(MutationError::Message(format_ureq_error("POST", url, err))),
    }
}

fn post_json<T: Serialize>(
    client: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<(), MutationError> {
    let origin = extract_origin(base_url);
    match apply_auth(
        client
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", &origin),
    )
    .send_json(payload)
    {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, resp)) => Err(map_post_status_error(url, code, resp)),
        Err(err) => Err(MutationError::Message(format_ureq_error("POST", url, err))),
    }
}

fn fetch_panes_for_machines(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
    machines: &[crate::core::MachineRow],
    connection: &str,
) -> (Vec<PaneRow>, BTreeMap<String, HerdrPaneMeta>) {
    let mut panes = Vec::new();
    let mut pane_meta = BTreeMap::new();
    for m in machines {
        if m.health == "available"
            && let Ok(subpath) = build_machine_windows_subpath(&m.name, connection)
            && let Ok(win_val) = fetch_json(client, &format!("{base_url}{prefix}{subpath}"))
        {
            panes.extend(parse_windows_json(&m.name, &win_val));
            for meta in parse_windows_meta_json(&m.name, &win_val) {
                pane_meta.insert(pane_meta_key(&meta.machine, &meta.pane_id), meta);
            }
        }
    }
    (panes, pane_meta)
}

/// Conditional `GET {prefix}/hc/connections` with `If-None-Match` / `304 Not Modified`,
/// falling back gracefully to a synthetic `"all"` profile on HTTP `404` (older servers).
pub fn fetch_hc_connections(
    base_url: &str,
    cache: &mut EtagCache,
) -> Result<FetchOutcome<HcConnectionsListResponse>, String> {
    let url = endpoint_url(base_url, "/hc/connections");
    let mut req = apply_auth(agent().get(&url));
    if let Some(etag) = cache.get(&url) {
        req = req.set("If-None-Match", etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            if resp.status() == 304 {
                return Ok(FetchOutcome::NotModified);
            }
            let val = resp
                .into_json::<Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            parse_hc_connections_json(&val)
                .map(FetchOutcome::Modified)
                .ok_or_else(|| format!("decode {url}: unexpected hc connections payload"))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            Ok(FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Ok(FetchOutcome::Modified(
            synthetic_all_hc_connections_response(),
        )),
        Err(err) => Err(format_ureq_error("GET", &url, err)),
    }
}

fn fetch_hc_connections_global(base_url: &str) -> Option<FetchOutcome<HcConnectionsListResponse>> {
    let mut guard = etag_cache().lock().ok()?;
    fetch_hc_connections(base_url, &mut guard).ok()
}

/// Register a dynamic per-user `hc` connection via `POST {prefix}/hc/connections/register`,
/// requiring a sealed [`VerifiedHcConnectionRegister`] witness.
pub fn register_hc_connection(
    base_url: &str,
    _witness: &VerifiedHcConnectionRegister,
    request: &HcConnectionRegisterRequest,
) -> Result<HcConnectionProfileDto, MutationError> {
    let url = endpoint_url(base_url, "/hc/connections/register");
    let val = post_json_value(agent(), base_url, &url, request)?;
    parse_hc_connection_profile_json(&val).ok_or_else(|| {
        MutationError::Message(format!("decode {url}: unexpected hc connection profile"))
    })
}

/// Remove a dynamic per-user `hc` connection via `POST {prefix}/hc/connections/remove`,
/// requiring a sealed [`VerifiedHcConnectionRemove`] witness.
pub fn remove_hc_connection(
    base_url: &str,
    witness: &VerifiedHcConnectionRemove,
    request: &HcConnectionRemoveRequest,
) -> Result<String, MutationError> {
    let url = endpoint_url(base_url, "/hc/connections/remove");
    post_json(agent(), base_url, &url, request)?;
    Ok(format!(
        "Removed hc connection '{}'.",
        witness.as_inner().connection_id
    ))
}

/// Decoded fleet terminal windows batch (`panes`, `pane_meta`).
pub type WindowsBatch = (Vec<PaneRow>, BTreeMap<String, HerdrPaneMeta>);

/// Conditional `GET {prefix}/windows` (when `connection == "all"`) or
/// `GET {prefix}/windows?connection=<id>` backed by `cache` (`If-None-Match` / `304 Not Modified`).
pub fn fetch_windows_for_connection(
    base_url: &str,
    connection: &str,
    cache: &mut EtagCache,
) -> Result<FetchOutcome<WindowsBatch>, String> {
    let subpath = build_windows_list_subpath(connection)?;
    let url = endpoint_url(base_url, &subpath);
    let mut req = apply_auth(agent().get(&url));
    if let Some(etag) = cache.get(&url) {
        req = req.set("If-None-Match", etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            if resp.status() == 304 {
                return Ok(FetchOutcome::NotModified);
            }
            let val = resp
                .into_json::<Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            parse_bulk_windows_json(&val)
                .map(FetchOutcome::Modified)
                .ok_or_else(|| format!("decode {url}: unexpected bulk windows payload"))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            Ok(FetchOutcome::NotModified)
        }
        Err(err) => Err(format_ureq_error("GET", &url, err)),
    }
}

/// Fetch panes immediately for a newly selected `hc` connection, bypassing cached ETags
/// so switching connection chips always replaces the viewport with fresh panes.
pub fn fetch_panes_for_connection_fresh(
    base_url: &str,
    connection: &str,
    machines: &[crate::core::MachineRow],
) -> Result<(Vec<PaneRow>, BTreeMap<String, HerdrPaneMeta>), String> {
    let base = normalize_base_url(base_url);
    let mut fresh_cache = EtagCache::new();
    match fetch_windows_for_connection(base, connection, &mut fresh_cache) {
        Ok(FetchOutcome::Modified(pair)) => {
            if let Ok(subpath) = build_windows_list_subpath(connection) {
                let url = endpoint_url(base, &subpath);
                if let Some(etag) = fresh_cache.get(&url) {
                    store_etag_for(&url, etag);
                }
            }
            Ok(pair)
        }
        Ok(FetchOutcome::NotModified) => Ok((Vec::new(), BTreeMap::new())),
        Err(_) => {
            let prefix = api_prefix(base);
            Ok(fetch_panes_for_machines(
                agent(),
                base,
                prefix,
                machines,
                connection,
            ))
        }
    }
}

/// Fetch fleet terminal windows for `connection` via bulk `GET /v1/windows[?connection=<id>]`
/// (with `ETag`/`304`), falling back transparently to per-machine `/v1/machines/{m}/windows`
/// on HTTP `404` or transport/decode error.
fn fetch_windows(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
    machines: &[crate::core::MachineRow],
    connection: &str,
) -> FetchOutcome<(Vec<PaneRow>, BTreeMap<String, HerdrPaneMeta>)> {
    let outcome = etag_cache()
        .lock()
        .ok()
        .and_then(|mut guard| fetch_windows_for_connection(base_url, connection, &mut guard).ok());
    match outcome {
        Some(FetchOutcome::NotModified) => FetchOutcome::NotModified,
        Some(FetchOutcome::Modified(pair)) => FetchOutcome::Modified(pair),
        None => FetchOutcome::Modified(fetch_panes_for_machines(
            client, base_url, prefix, machines, connection,
        )),
    }
}

fn fetch_whoami_with_client(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<CallerWhoamiDto> {
    fetch_json(client, &format!("{base_url}{prefix}/whoami"))
        .ok()
        .and_then(|val| parse_whoami_json(&val))
}

fn fetch_fairness(client: &ureq::Agent, base_url: &str, prefix: &str) -> Option<FairnessStatusDto> {
    fetch_json(client, &format!("{base_url}{prefix}/fairness"))
        .ok()
        .and_then(|val| parse_fairness_status_json(&val))
}

fn fetch_presence(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<Vec<PresenceEntryDto>> {
    fetch_json(client, &format!("{base_url}{prefix}/presence"))
        .ok()
        .map(|val| parse_presence_list_json(&val))
}

/// Send a viewer presence heartbeat to `POST {prefix}/presence`.
pub fn send_presence_heartbeat(
    base_url: &str,
    request: &PresenceHeartbeatRequest,
) -> Result<PresenceEntryDto, String> {
    let url = endpoint_url(base_url, "/presence");
    let val =
        post_json_value(agent(), base_url, &url, request).map_err(MutationError::into_message)?;
    serde_json::from_value::<PresenceEntryDto>(val).map_err(|err| format!("decode {url}: {err}"))
}

/// Fetch live floor-control state for `(machine, pane_id)` via
/// `GET {prefix}/machines/{m}/windows/{p}/control`.
pub fn fetch_pane_control(
    base_url: &str,
    machine: &str,
    pane_id: &str,
) -> Result<PaneControlStateDto, String> {
    let subpath = build_pane_control_subpath(machine, pane_id)?;
    let url = endpoint_url(base_url, &subpath);
    let val = fetch_json(agent(), &url)?;
    parse_pane_control_state_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected pane control payload"))
}

/// Acquire (or admin force-takeover) floor control for a verified `(machine, pane_id)`.
pub fn acquire_pane_control(
    base_url: &str,
    witness: &VerifiedPaneControlAcquire,
    ttl_ms: Option<u64>,
) -> Result<PaneControlStateDto, MutationError> {
    let p = witness.as_inner();
    let (subpath, req) = build_pane_control_acquire_request(
        p.machine.as_str(),
        p.pane_id.as_str(),
        ttl_ms,
        p.force,
    )?;
    let url = endpoint_url(base_url, &subpath);
    let val = post_json_value(agent(), base_url, &url, &req)?;
    parse_pane_control_state_json(&val)
        .ok_or_else(|| MutationError::Message(format!("decode {url}: unexpected pane control")))
}

/// Release floor control for a verified `(machine, pane_id)`.
pub fn release_pane_control(
    base_url: &str,
    witness: &VerifiedPaneControlRelease,
    force: bool,
) -> Result<PaneControlStateDto, MutationError> {
    let p = witness.as_inner();
    let (subpath, req) =
        build_pane_control_release_request(p.machine.as_str(), p.pane_id.as_str(), force)?;
    let url = endpoint_url(base_url, &subpath);
    let val = post_json_value(agent(), base_url, &url, &req)?;
    parse_pane_control_state_json(&val)
        .ok_or_else(|| MutationError::Message(format!("decode {url}: unexpected pane control")))
}

/// Batch-renew all live claims held by a verified session via `POST {prefix}/claims/renew-session`.
pub fn renew_session_claims(
    base_url: &str,
    witness: &VerifiedSessionRenew,
    tool: Option<&str>,
    lease_minutes: Option<u64>,
) -> Result<RenewSessionResponse, MutationError> {
    let req = build_renew_session_request(&witness.as_inner().session, tool, lease_minutes)?;
    let url = endpoint_url(base_url, "/claims/renew-session");
    let val = post_json_value(agent(), base_url, &url, &req)?;
    parse_renew_session_response_json(&val).ok_or_else(|| {
        MutationError::Message(format!("decode {url}: unexpected renew-session payload"))
    })
}

/// Conditional `GET {prefix}/slurm/status` with `If-None-Match` / `304 Not Modified`
/// backed by `cache`, falling back gracefully to `Ok(FetchOutcome::Modified(None))` when
/// an older coordinator returns HTTP `404`.
pub fn fetch_slurm_status(
    base_url: &str,
    cache: &mut EtagCache,
) -> Result<FetchOutcome<Option<SlurmClusterStatusDto>>, String> {
    let url = endpoint_url(base_url, "/slurm/status");
    let mut req = apply_auth(agent().get(&url));
    if let Some(etag) = cache.get(&url) {
        req = req.set("If-None-Match", etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            if resp.status() == 304 {
                return Ok(FetchOutcome::NotModified);
            }
            let val = resp
                .into_json::<Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            Ok(FetchOutcome::Modified(parse_slurm_status_json(&val)))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            Ok(FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Ok(FetchOutcome::Modified(None)),
        Err(err) => Err(format_ureq_error("GET", &url, err)),
    }
}

fn fetch_slurm_status_global(
    base_url: &str,
) -> Option<FetchOutcome<Option<SlurmClusterStatusDto>>> {
    let mut guard = etag_cache().lock().ok()?;
    fetch_slurm_status(base_url, &mut guard).ok()
}

/// Unconditional `GET {prefix}/slurm/status` for live Slurm monitor refresh.
pub fn fetch_slurm_status_live(base_url: &str) -> Result<Option<SlurmClusterStatusDto>, String> {
    let url = endpoint_url(base_url, "/slurm/status");
    match apply_auth(agent().get(&url)).call() {
        Ok(resp) => {
            let val = resp
                .into_json::<Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            Ok(parse_slurm_status_json(&val))
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(err) => Err(format_ureq_error("GET", &url, err)),
    }
}

/// Fetch a single Slurm job's live metadata and stdout/stderr log tails via
/// `GET {prefix}/slurm/jobs/{id}`.
pub fn fetch_slurm_job_detail(
    base_url: &str,
    job_id: &str,
) -> Result<crate::core::SlurmJobDetailView, String> {
    let subpath = build_slurm_job_detail_subpath(job_id)?;
    let url = endpoint_url(base_url, &subpath);
    match apply_auth(agent().get(&url)).call() {
        Ok(resp) => {
            let val = resp
                .into_json::<Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            parse_slurm_job_detail_json(&val)
                .ok_or_else(|| format!("decode {url}: unexpected slurm job detail payload"))
        }
        Err(err) => Err(format_ureq_error("GET", &url, err)),
    }
}

/// Submit a bounded Slurm batch job via `POST {prefix}/slurm/submit` using a sealed
/// [`VerifiedSlurmSubmit`] witness.
pub fn submit_slurm_job(
    base_url: &str,
    witness: &VerifiedSlurmSubmit,
    expected_rv: Option<u64>,
) -> Result<SlurmJobSummaryDto, MutationError> {
    let p = witness.as_inner();
    let request = SlurmSubmitRequest {
        partition: p.partition.clone(),
        cpus: p.cpus,
        memory_mb: p.memory_mb,
        gpus: p.gpus,
        time_limit_minutes: p.time_limit_minutes,
        command: p.command.clone(),
        work_id: None,
        tenant: None,
        job_label: p.job_label.clone(),
        expected_rv,
        depends_on_job_ids: Vec::new(),
        working_dir: None,
        repository: None,
        change_id: None,
    };
    let url = endpoint_url(base_url, "/slurm/submit");
    let val = post_json_value(agent(), base_url, &url, &request)?;
    parse_slurm_job_summary_json(&val).ok_or_else(|| {
        MutationError::Message(format!("decode {url}: unexpected slurm job payload"))
    })
}

/// Cancel a non-terminal Slurm batch job via `POST {prefix}/slurm/jobs/{id}/cancel` using a sealed
/// [`VerifiedSlurmCancel`] witness.
pub fn cancel_slurm_job(
    base_url: &str,
    witness: &VerifiedSlurmCancel,
    reason: Option<&str>,
) -> Result<String, MutationError> {
    let id = witness.as_inner().job_id.as_str();
    let (subpath, validated_req) = build_slurm_cancel_request(id, reason)?;
    let url = endpoint_url(base_url, &subpath);
    post_json(agent(), base_url, &url, &validated_req)?;
    Ok(format!("Cancelled Slurm job {}.", abbreviate_id(id, 12)))
}

/// Auto-import Cairn changes across enrolled projects via `POST {prefix}/projects/sync-cairns`
/// using a sealed [`VerifiedProjectsSyncCairns`] witness.
pub fn sync_project_cairns(
    base_url: &str,
    witness: &VerifiedProjectsSyncCairns,
    include_incomplete: bool,
) -> Result<ProjectsSyncCairnsResponse, MutationError> {
    let request = build_projects_sync_cairns_request(
        witness.as_inner().repository.as_ref().map(|r| r.as_str()),
        include_incomplete,
    )?;
    let url = endpoint_url(base_url, "/projects/sync-cairns");
    let val = post_json_value(agent(), base_url, &url, &request)?;
    parse_projects_sync_cairns_response_json(&val).ok_or_else(|| {
        MutationError::Message(format!("decode {url}: unexpected sync-cairns payload"))
    })
}

/// Preview (dry-run) a Slurm coding-agent Cairn DAG wave via `POST {prefix}/slurm/cairn-dag/launch`
/// using a sealed [`VerifiedSlurmCairnDagPlan`] witness.
pub fn plan_slurm_cairn_dag(
    base_url: &str,
    witness: &VerifiedSlurmCairnDagPlan,
) -> Result<SlurmCairnDagLaunchResponse, MutationError> {
    let p = witness.as_inner();
    let request = SlurmCairnDagLaunchRequest {
        repository: p.repository.as_str().to_owned(),
        root_change_id: p.root_change_id.as_ref().map(|c| c.as_str().to_owned()),
        agent_kind: Some(p.agent_kind.to_owned()),
        partition: p.partition.clone(),
        cpus: p.cpus,
        memory_mb: p.memory_mb,
        time_limit_minutes: p.time_limit_minutes,
        dry_run: true,
    };
    let url = endpoint_url(base_url, "/slurm/cairn-dag/launch");
    let val = post_json_value(agent(), base_url, &url, &request)?;
    parse_slurm_cairn_dag_launch_response_json(&val).ok_or_else(|| {
        MutationError::Message(format!("decode {url}: unexpected slurm cairn-dag payload"))
    })
}

/// Launch a live (`dry_run: false`) Slurm coding-agent Cairn DAG wave via
/// `POST {prefix}/slurm/cairn-dag/launch` using a sealed [`VerifiedSlurmCairnDagLaunch`] witness.
pub fn launch_slurm_cairn_dag(
    base_url: &str,
    witness: &VerifiedSlurmCairnDagLaunch,
) -> Result<SlurmCairnDagLaunchResponse, MutationError> {
    let p = witness.as_inner();
    let request = SlurmCairnDagLaunchRequest {
        repository: p.repository.as_str().to_owned(),
        root_change_id: p.root_change_id.as_ref().map(|c| c.as_str().to_owned()),
        agent_kind: Some(p.agent_kind.to_owned()),
        partition: Some(p.partition.clone()),
        cpus: p.cpus,
        memory_mb: p.memory_mb,
        time_limit_minutes: p.time_limit_minutes,
        dry_run: false,
    };
    let url = endpoint_url(base_url, "/slurm/cairn-dag/launch");
    let val = post_json_value(agent(), base_url, &url, &request)?;
    parse_slurm_cairn_dag_launch_response_json(&val).ok_or_else(|| {
        MutationError::Message(format!("decode {url}: unexpected slurm cairn-dag payload"))
    })
}

/// Decoded work queue payload returned by [`fetch_work_scoped`].
#[derive(Clone, Debug)]
pub struct WorkScopeBatch {
    pub work: Vec<WorkRow>,
    pub work_meta: BTreeMap<String, WorkItemMeta>,
    pub work_summary: WorkQueueSummary,
}

/// Fetch `/v1/work` (optionally `?mine=true`) fresh on explicit scope toggle.
///
/// Bypasses `If-None-Match` so toggling `MINE ONLY` ON -> OFF -> ON never stalls on
/// a cached HTTP `304 Not Modified` from the previous scope.
pub fn fetch_work_scoped(
    base_url: &str,
    mine_only: bool,
) -> Result<FetchOutcome<WorkScopeBatch>, String> {
    let client = agent();
    let url = if mine_only {
        endpoint_url(base_url, "/work?mine=true")
    } else {
        endpoint_url(base_url, "/work")
    };
    let val = fetch_json(client, &url)?;
    let work = parse_work_json(&val);
    let (work_meta, work_summary) = parse_work_meta_and_summary(&val);
    Ok(FetchOutcome::Modified(WorkScopeBatch {
        work,
        work_meta,
        work_summary,
    }))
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
    let url = endpoint_url(base_url, "/reconcile/plan");
    let val = fetch_json(agent(), &url)?;
    parse_reconcile_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected reconcile plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/remediate/plan` remediation preview.
pub fn fetch_remediation_plan(
    base_url: &str,
    payload: Value,
) -> Result<RemediationPreview, String> {
    let url = endpoint_url(base_url, "/remediate/plan");
    let val =
        post_json_value(agent(), base_url, &url, &payload).map_err(MutationError::into_message)?;
    parse_remediation_plan_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected remediation plan payload"))
}

/// Fetch read-only dry-run `POST {prefix}/compute/scale/plan` autoscaling decision.
pub fn fetch_compute_scale_plan(
    base_url: &str,
    payload: Value,
) -> Result<AutoscaleDecisionView, String> {
    let url = endpoint_url(base_url, "/compute/scale/plan");
    let val =
        post_json_value(agent(), base_url, &url, &payload).map_err(MutationError::into_message)?;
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

fn fetch_merge_train_status_conditional(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<FetchOutcome<MergeTrainStatusView>> {
    let url = format!("{base_url}{prefix}/merge-train/status");
    match fetch_json_conditional(client, &url).ok()? {
        FetchOutcome::NotModified => Some(FetchOutcome::NotModified),
        FetchOutcome::Modified(val) => {
            parse_merge_train_status_json(&val).map(FetchOutcome::Modified)
        }
    }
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

fn fetch_projects_conditional(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<FetchOutcome<Vec<ProjectRecordView>>> {
    let url = format!("{base_url}{prefix}/projects");
    fetch_json_conditional(client, &url)
        .ok()
        .map(|outcome| outcome.map(|val| parse_projects_json(&val)))
}

fn fetch_cairn_changes_conditional(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
) -> Option<FetchOutcome<Vec<CairnChangeSummaryView>>> {
    let url = format!("{base_url}{prefix}/cairn/changes");
    fetch_json_conditional(client, &url)
        .ok()
        .map(|outcome| outcome.map(|val| parse_cairn_changes_json(&val)))
}

/// Lazily fetch archived Cairn changes from `GET {prefix}/cairn/changes?include_archived=true`.
///
/// Kept off the periodic poll loop because archived payloads can exceed 1 MB / 1s
/// whereas active-only `/cairn/changes` stays ~87 KB / ~25ms.
pub fn fetch_archived_cairn_changes(base_url: &str) -> Result<Vec<CairnChangeSummaryView>, String> {
    let url = endpoint_url(base_url, "/cairn/changes?include_archived=true");
    let val = fetch_json(agent(), &url)?;
    let all = parse_cairn_changes_json(&val);
    Ok(all
        .into_iter()
        .filter(|c| c.archived || c.stage.eq_ignore_ascii_case("archived"))
        .collect())
}

/// Fetch full Cairn change artifacts and task checklist from `GET {prefix}/cairn/detail`.
pub fn fetch_cairn_detail(
    base_url: &str,
    repository: &str,
    change_id: &str,
    archived: bool,
) -> Result<CairnChangeDetailView, String> {
    let subpath = build_cairn_detail_subpath(repository, change_id, archived)?;
    let url = endpoint_url(base_url, &subpath);
    let val = fetch_json(agent(), &url)?;
    parse_cairn_detail_json(&val)
        .ok_or_else(|| format!("decode {url}: unexpected Cairn detail payload"))
}

/// Poll `GET /v1/watch?since=<rv>` (or `/api/fleet/watch?since=<rv>`),
/// surfacing `410 Gone` (and `400` stale/ahead cursor) as `WatchPollBatch { resync_required: true, .. }`.
pub fn poll_watch(base_url: &str, since_rv: u64) -> Result<WatchPollBatch, String> {
    let client = agent();
    let url = endpoint_url(base_url, &format!("/watch?since={since_rv}"));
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
        Err(err) => Err(format_ureq_error("GET", &url, err)),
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
            snapshot: Box::new(fetch_snapshot_for_connection(base_url, connection)),
        };
    }
    match poll_watch(base_url, current_rv) {
        Ok(batch) if !batch.resync_required => WatchStepOutcome::Batch(batch),
        Ok(_) => WatchStepOutcome::Resynced {
            reason: "410 resync_required".to_owned(),
            snapshot: Box::new(fetch_snapshot_for_connection(base_url, connection)),
        },
        Err(err) => WatchStepOutcome::Resynced {
            reason: format!("watch fallback: {err}"),
            snapshot: Box::new(fetch_snapshot_for_connection(base_url, connection)),
        },
    }
}

fn fetch_legacy_snapshot(
    client: &ureq::Agent,
    base_url: &str,
    prefix: &str,
    now_ms: u64,
    prev: Option<&CockpitSnapshot>,
    connection: &str,
) -> CockpitSnapshot {
    let machines_res = fetch_json(client, &format!("{base_url}{prefix}/machines"));
    let claims_res = fetch_json(client, &format!("{base_url}{prefix}/claims"));
    let work_url = format!("{base_url}{prefix}/work");
    let work_res = fetch_json_conditional(client, &work_url);
    let attempts_res = fetch_json(client, &format!("{base_url}{prefix}/attempts"));
    let dispatch_val = fetch_dispatch_status(client, base_url, prefix);
    let dispatch_state =
        dispatch_state_from_value(dispatch_val.as_ref()).unwrap_or_else(|| "unknown".to_owned());
    let reconcile_plan = fetch_reconcile_plan(base_url).ok();
    let tokens = fetch_tokens(client, base_url, prefix).unwrap_or_default();
    let approvals = fetch_approvals(client, base_url, prefix).unwrap_or_default();
    let merge_train = match fetch_merge_train_status_conditional(client, base_url, prefix) {
        Some(FetchOutcome::Modified(mt)) => Some(mt),
        Some(FetchOutcome::NotModified) => prev.and_then(|s| s.merge_train.clone()),
        None => None,
    };
    let workload_identity = fetch_workload_identity(client, base_url);
    let projects = match fetch_projects_conditional(client, base_url, prefix) {
        Some(FetchOutcome::Modified(p)) => p,
        Some(FetchOutcome::NotModified) => prev.map(|s| s.projects.clone()).unwrap_or_default(),
        None => Vec::new(),
    };
    let cairn_changes = match fetch_cairn_changes_conditional(client, base_url, prefix) {
        Some(FetchOutcome::Modified(c)) => c,
        Some(FetchOutcome::NotModified) => {
            prev.map(|s| s.cairn_changes.clone()).unwrap_or_default()
        }
        None => Vec::new(),
    };
    let whoami = fetch_whoami_with_client(client, base_url, prefix)
        .or_else(|| prev.and_then(|s| s.whoami.clone()));
    let fairness =
        fetch_fairness(client, base_url, prefix).or_else(|| prev.and_then(|s| s.fairness.clone()));
    let presence = fetch_presence(client, base_url, prefix)
        .unwrap_or_else(|| prev.map(|s| s.presence.clone()).unwrap_or_default());
    let slurm_status = match fetch_slurm_status_global(base_url) {
        Some(FetchOutcome::Modified(s)) => s,
        Some(FetchOutcome::NotModified) | None => prev.and_then(|s| s.slurm_status.clone()),
    };
    let (hc_connections, hc_connections_rv) = match fetch_hc_connections_global(base_url) {
        Some(FetchOutcome::Modified(list)) => (list.connections, list.rv),
        Some(FetchOutcome::NotModified) | None => prev.map_or_else(
            || (synthetic_all_hc_connections_response().connections, 0),
            |s| (s.hc_connections.clone(), s.hc_connections_rv),
        ),
    };

    match machines_res {
        Ok(machines_val) => {
            let machines = parse_machines_json(&machines_val);
            let claims = claims_res
                .as_ref()
                .map(parse_claims_json)
                .unwrap_or_default();
            let claim_meta = claims_res
                .as_ref()
                .map(parse_claim_meta_json)
                .unwrap_or_default();
            let (work, mut work_meta, work_summary) = match work_res {
                Ok(FetchOutcome::Modified(ref val)) => {
                    let w = parse_work_json(val);
                    let (wm, ws) = parse_work_meta_and_summary(val);
                    (w, wm, ws)
                }
                Ok(FetchOutcome::NotModified) => prev.map_or_else(
                    || (Vec::new(), BTreeMap::new(), WorkQueueSummary::default()),
                    |s| (s.work.clone(), s.work_meta.clone(), s.work_summary.clone()),
                ),
                Err(_) => (Vec::new(), BTreeMap::new(), WorkQueueSummary::default()),
            };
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
            let (panes, pane_meta) =
                match fetch_windows(client, base_url, prefix, &machines, connection) {
                    FetchOutcome::Modified(pair) => pair,
                    FetchOutcome::NotModified => prev.map_or_else(
                        || (Vec::new(), BTreeMap::new()),
                        |s| (s.panes.clone(), s.pane_meta.clone()),
                    ),
                };
            CockpitSnapshot {
                machines,
                claims,
                claim_meta,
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
                whoami,
                fairness,
                presence,
                slurm_status,
                hc_connections,
                hc_connections_rv,
            }
        }
        Err(err) => CockpitSnapshot {
            dispatch_state: "unreachable".to_owned(),
            error: Some(err),
            whoami,
            ..CockpitSnapshot::default()
        },
    }
}

/// Conditional snapshot refresh using `If-None-Match` / `ETag` across `/v1/snapshot`,
/// `/v1/windows[?connection=<id>]`, `/v1/hc/connections`, `/v1/projects`, and `/v1/cairn/changes`.
///
/// Returns `FetchOutcome::NotModified` when the server confirms via HTTP `304` that none of
/// the snapshot or auxiliary collections changed, avoiding unnecessary JSON re-parsing and UI churn.
#[must_use]
pub fn fetch_snapshot_cached_for_connection(
    base_url: &str,
    prev: Option<&CockpitSnapshot>,
    connection: &str,
) -> FetchOutcome<CockpitSnapshot> {
    let base = normalize_base_url(base_url);
    let client = agent();
    let prefix = api_prefix(base);
    let now_ms = unix_now_ms();
    let snap_url = format!("{base}{prefix}/snapshot");

    match fetch_text_conditional(client, &snap_url) {
        Ok(FetchOutcome::NotModified) => {
            let Some(prev_snap) = prev else {
                // No previous snapshot in memory; clear cache and force a fresh read.
                clear_etag_cache();
                return FetchOutcome::Modified(fetch_snapshot_for_connection(base, connection));
            };
            let mut next = prev_snap.clone();
            next.observed_at_ms = now_ms;
            next.error = None;
            let mut changed = false;

            if let FetchOutcome::Modified((panes, pane_meta)) =
                fetch_windows(client, base, prefix, &next.machines, connection)
                && (next.panes != panes || next.pane_meta != pane_meta)
            {
                next.panes = panes;
                next.pane_meta = pane_meta;
                changed = true;
            }
            if let Some(FetchOutcome::Modified(hc_list)) = fetch_hc_connections_global(base)
                && (next.hc_connections != hc_list.connections
                    || next.hc_connections_rv != hc_list.rv)
            {
                next.hc_connections = hc_list.connections;
                next.hc_connections_rv = hc_list.rv;
                changed = true;
            }
            if let Some(FetchOutcome::Modified(projects)) =
                fetch_projects_conditional(client, base, prefix)
                && next.projects != projects
            {
                next.projects = projects;
                changed = true;
            }
            if let Some(FetchOutcome::Modified(cairn_changes)) =
                fetch_cairn_changes_conditional(client, base, prefix)
                && next.cairn_changes != cairn_changes
            {
                next.cairn_changes = cairn_changes;
                changed = true;
            }
            if let Some(whoami) = fetch_whoami_with_client(client, base, prefix)
                && next.whoami.as_ref() != Some(&whoami)
            {
                next.whoami = Some(whoami);
                changed = true;
            }
            if let Some(fairness) = fetch_fairness(client, base, prefix)
                && next.fairness.as_ref() != Some(&fairness)
            {
                next.fairness = Some(fairness);
                changed = true;
            }
            if let Some(presence) = fetch_presence(client, base, prefix)
                && next.presence != presence
            {
                next.presence = presence;
                changed = true;
            }
            if let Some(FetchOutcome::Modified(slurm_status)) = fetch_slurm_status_global(base)
                && next.slurm_status != slurm_status
            {
                next.slurm_status = slurm_status;
                changed = true;
            }
            if let Some(FetchOutcome::Modified(merge_train)) =
                fetch_merge_train_status_conditional(client, base, prefix)
                && next.merge_train.as_ref() != Some(&merge_train)
            {
                next.merge_train = Some(merge_train);
                changed = true;
            }

            if changed {
                FetchOutcome::Modified(next)
            } else {
                FetchOutcome::NotModified
            }
        }
        Ok(FetchOutcome::Modified(raw)) => {
            if let Some(mut snap) = parse_snapshot_json(&raw, now_ms) {
                let dispatch_val = fetch_dispatch_status(client, base, prefix);
                if let Some(dispatch) = dispatch_state_from_value(dispatch_val.as_ref()) {
                    snap.dispatch_state = dispatch;
                }
                enrich_work_meta_with_fallbacks(
                    &snap.work,
                    &mut snap.work_meta,
                    None,
                    dispatch_val.as_ref(),
                );
                match fetch_windows(client, base, prefix, &snap.machines, connection) {
                    FetchOutcome::Modified((panes, pane_meta)) => {
                        snap.panes = panes;
                        snap.pane_meta = pane_meta;
                    }
                    FetchOutcome::NotModified => {
                        if let Some(prev_snap) = prev {
                            snap.panes = prev_snap.panes.clone();
                            snap.pane_meta = prev_snap.pane_meta.clone();
                        }
                    }
                }
                match fetch_hc_connections_global(base) {
                    Some(FetchOutcome::Modified(hc_list)) => {
                        snap.hc_connections = hc_list.connections;
                        snap.hc_connections_rv = hc_list.rv;
                    }
                    Some(FetchOutcome::NotModified) => {
                        if let Some(prev_snap) = prev {
                            snap.hc_connections = prev_snap.hc_connections.clone();
                            snap.hc_connections_rv = prev_snap.hc_connections_rv;
                        }
                    }
                    None => {
                        if let Some(prev_snap) = prev {
                            snap.hc_connections = prev_snap.hc_connections.clone();
                            snap.hc_connections_rv = prev_snap.hc_connections_rv;
                        } else {
                            snap.hc_connections =
                                synthetic_all_hc_connections_response().connections;
                        }
                    }
                }
                snap.reconcile_plan = fetch_reconcile_plan(base)
                    .ok()
                    .or_else(|| prev.and_then(|s| s.reconcile_plan.clone()));
                if let Some(tokens) = fetch_tokens(client, base, prefix) {
                    snap.tokens = tokens;
                } else if snap.tokens.is_empty()
                    && let Some(prev_snap) = prev
                {
                    snap.tokens = prev_snap.tokens.clone();
                }
                if let Some(approvals) = fetch_approvals(client, base, prefix) {
                    snap.approvals = approvals;
                } else if snap.approvals.is_empty()
                    && let Some(prev_snap) = prev
                {
                    snap.approvals = prev_snap.approvals.clone();
                }
                match fetch_merge_train_status_conditional(client, base, prefix) {
                    Some(FetchOutcome::Modified(merge_train)) => {
                        snap.merge_train = Some(merge_train);
                    }
                    Some(FetchOutcome::NotModified) | None if snap.merge_train.is_none() => {
                        snap.merge_train = prev.and_then(|s| s.merge_train.clone());
                    }
                    Some(FetchOutcome::NotModified) | None => {}
                }
                snap.workload_identity = fetch_workload_identity(client, base)
                    .or_else(|| prev.and_then(|s| s.workload_identity.clone()));
                match fetch_projects_conditional(client, base, prefix) {
                    Some(FetchOutcome::Modified(projects)) => snap.projects = projects,
                    Some(FetchOutcome::NotModified) | None => {
                        if snap.projects.is_empty()
                            && let Some(prev_snap) = prev
                        {
                            snap.projects = prev_snap.projects.clone();
                        }
                    }
                }
                match fetch_cairn_changes_conditional(client, base, prefix) {
                    Some(FetchOutcome::Modified(cairn_changes)) => {
                        snap.cairn_changes = cairn_changes;
                    }
                    Some(FetchOutcome::NotModified) | None => {
                        if snap.cairn_changes.is_empty()
                            && let Some(prev_snap) = prev
                        {
                            snap.cairn_changes = prev_snap.cairn_changes.clone();
                        }
                    }
                }
                snap.whoami = fetch_whoami_with_client(client, base, prefix)
                    .or_else(|| prev.and_then(|s| s.whoami.clone()));
                snap.fairness = fetch_fairness(client, base, prefix)
                    .or_else(|| prev.and_then(|s| s.fairness.clone()));
                snap.presence = fetch_presence(client, base, prefix)
                    .unwrap_or_else(|| prev.map(|s| s.presence.clone()).unwrap_or_default());
                match fetch_slurm_status_global(base) {
                    Some(FetchOutcome::Modified(slurm_status)) => snap.slurm_status = slurm_status,
                    Some(FetchOutcome::NotModified) => {
                        if let Some(prev_snap) = prev {
                            snap.slurm_status = prev_snap.slurm_status.clone();
                        }
                    }
                    None => {
                        if snap.slurm_status.is_none() {
                            snap.slurm_status = prev.and_then(|s| s.slurm_status.clone());
                        }
                    }
                }
                FetchOutcome::Modified(snap)
            } else {
                FetchOutcome::Modified(fetch_legacy_snapshot(
                    client, base, prefix, now_ms, prev, connection,
                ))
            }
        }
        Err(ConditionalGetError::NotFound) => FetchOutcome::Modified(fetch_legacy_snapshot(
            client, base, prefix, now_ms, prev, connection,
        )),
        Err(ConditionalGetError::Other(err)) => FetchOutcome::Modified(CockpitSnapshot {
            dispatch_state: "unreachable".to_owned(),
            error: Some(err),
            whoami: prev.and_then(|s| s.whoami.clone()),
            ..CockpitSnapshot::default()
        }),
    }
}

#[must_use]
pub fn fetch_snapshot_for_connection(base_url: &str, connection: &str) -> CockpitSnapshot {
    clear_etag_cache();
    match fetch_snapshot_cached_for_connection(base_url, None, connection) {
        FetchOutcome::Modified(snap) => snap,
        FetchOutcome::NotModified => CockpitSnapshot::default(),
    }
}

#[must_use]
pub fn fetch_snapshot(base_url: &str) -> CockpitSnapshot {
    fetch_snapshot_for_connection(base_url, HC_ALL_CONNECTION_ID)
}

/// Probe the live `/api/events` SSE stream on `base_url` and return `Ok(event_name)`
/// once one live SSE event frame arrives (used by the SSE push listener).
pub fn wait_next_sse_event(base_url: &str) -> Result<String, String> {
    let base = normalize_base_url(base_url);
    let url = format!("{base}/api/events");
    let resp = apply_auth(sse_agent().get(&url).set("Accept", "text/event-stream"))
        .call()
        .map_err(|err| format_ureq_error("SSE", &url, err))?;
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

pub fn pause_machine(
    base_url: &str,
    witness: &VerifiedMachinePause,
    reason: &str,
) -> Result<String, MutationError> {
    let machine = witness.as_inner().machine.as_str();
    let (subpath, payload) = build_pause_machine_request(machine, reason)?;
    let url = endpoint_url(base_url, &subpath);
    post_json(agent(), base_url, &url, &payload)?;
    Ok(format!("Paused host {machine}."))
}

pub fn resume_machine(
    base_url: &str,
    witness: &VerifiedMachineResume,
) -> Result<String, MutationError> {
    let machine = witness.as_inner().machine.as_str();
    let (subpath, payload) = build_resume_machine_request(machine)?;
    let url = endpoint_url(base_url, &subpath);
    post_json(agent(), base_url, &url, &payload)?;
    Ok(format!("Resumed host {machine}."))
}

pub fn force_clear_finalizer(
    base_url: &str,
    witness: &VerifiedFinalizerForceClear,
) -> Result<String, MutationError> {
    let p = witness.as_inner();
    let key = crate::core::finalizer_key_wire_str(p.key);
    let (subpath, payload) = build_force_clear_request(&p.attempt_id, key, &p.reason)?;
    let url = endpoint_url(base_url, &subpath);
    post_json(agent(), base_url, &url, &payload)?;
    Ok(format!(
        "Force-cleared finalizer '{key}' on attempt {}.",
        p.attempt_id
    ))
}

/// Trigger `POST /v1/merge-train/flush` using a sealed [`VerifiedMergeTrainFlush`] witness.
pub fn flush_merge_train(
    base_url: &str,
    _witness: &VerifiedMergeTrainFlush,
    actor: Option<&str>,
) -> Result<String, MutationError> {
    let req = build_merge_train_flush_request(actor);
    let url = endpoint_url(base_url, "/merge-train/flush");
    post_json(agent(), base_url, &url, &req)?;
    Ok("Flushed merge train batch.".to_owned())
}

/// Trigger `POST /v1/merge-train/reorder` using a sealed [`VerifiedMergeTrainReorder`] witness.
pub fn reorder_merge_train(
    base_url: &str,
    witness: &VerifiedMergeTrainReorder,
) -> Result<String, MutationError> {
    let p = witness.as_inner();
    let payload = build_merge_train_reorder_payload(p.pr_number, p.new_position, Some(&p.actor))?;
    let url = endpoint_url(base_url, "/merge-train/reorder");
    post_json(agent(), base_url, &url, &payload)?;
    Ok(format!(
        "Moved PR #{} to merge queue position #{}.",
        p.pr_number, p.new_position
    ))
}

/// Trigger `POST /v1/merge-train/enqueue` using a sealed [`VerifiedMergeTrainEnqueue`] witness.
pub fn enqueue_merge_train(
    base_url: &str,
    witness: &VerifiedMergeTrainEnqueue,
    change_id: Option<&str>,
    author: &str,
    last_green_ms: Option<u64>,
    touched_paths: &[String],
) -> Result<String, MutationError> {
    let p = witness.as_inner();
    let payload = build_merge_train_enqueue_payload(
        p.pr_number,
        p.repository.as_str(),
        &p.target_branch,
        &p.head_sha,
        change_id,
        author,
        true,
        last_green_ms,
        touched_paths,
        Some(&p.actor),
    )?;
    let url = endpoint_url(base_url, "/merge-train/enqueue");
    post_json(agent(), base_url, &url, &payload)?;
    Ok(format!(
        "Enqueued PR #{} ({} -> {}) onto merge train.",
        p.pr_number, p.repository, p.target_branch
    ))
}

#[derive(Clone, Debug)]
pub struct MutationOutcome {
    pub message: String,
    pub live_policy: Option<LivePolicyView>,
    pub autoscale_decision: Option<AutoscaleDecisionView>,
    pub cairn_validation: Option<CairnValidationResultView>,
    pub registered_hc_connection: Option<HcConnectionProfileDto>,
    pub removed_hc_connection_id: Option<String>,
    pub slurm_cairn_dag_wave: Option<SlurmCairnDagLaunchResponse>,
}

impl MutationOutcome {
    fn text(message: String) -> Self {
        Self {
            message,
            live_policy: None,
            autoscale_decision: None,
            cairn_validation: None,
            registered_hc_connection: None,
            removed_hc_connection_id: None,
            slurm_cairn_dag_wave: None,
        }
    }
}

pub fn execute_mutation_for_connection(
    base_url: &str,
    mutation: &PendingMutation,
    connection: &str,
) -> Result<MutationOutcome, MutationError> {
    let base = normalize_base_url(base_url);
    let client = agent();
    let prefix = api_prefix(base);
    let (subpath, payload, label) = match mutation {
        PendingMutation::DrainMachine { witness } => {
            let p = witness.as_inner();
            let (path, body) = build_drain_machine_request(p.machine.as_str(), p.draining)?;
            (
                path,
                body,
                if p.draining {
                    format!("Drained host {}.", p.machine)
                } else {
                    format!("Undrained host {}.", p.machine)
                },
            )
        }
        PendingMutation::PauseMachine { witness, reason } => {
            let msg = pause_machine(base, witness, reason)?;
            return Ok(MutationOutcome::text(msg));
        }
        PendingMutation::ResumeMachine { witness } => {
            let msg = resume_machine(base, witness)?;
            return Ok(MutationOutcome::text(msg));
        }
        PendingMutation::DispatchPause { witness } => {
            let pause = witness.as_inner().pause;
            (
                if pause {
                    "/dispatch/pause".to_owned()
                } else {
                    "/dispatch/resume".to_owned()
                },
                serde_json::json!({ "reason": "kiln-cockpit-gui operator action" }),
                if pause {
                    "Fleet dispatch paused.".to_owned()
                } else {
                    "Fleet dispatch resumed.".to_owned()
                },
            )
        }
        PendingMutation::RenewClaim { witness, scope } => {
            let p = witness.as_inner();
            let (path, body, renew_minutes) =
                build_renew_claim_request(p.identity.as_str(), p.fence, scope)?;
            let url = format!("{base}{prefix}{path}");
            let val = post_json_value(client, base, &url, &body)?;
            check_claim_mutation_outcome("renewed", &val)?;
            let bumped = parse_renew_claim_bumped_fence(&val);
            return Ok(MutationOutcome::text(format_renew_claim_notice(
                scope,
                p.fence,
                bumped,
                renew_minutes,
            )));
        }
        PendingMutation::ReleaseClaim { witness, scope } => {
            let p = witness.as_inner();
            let (path, body) = build_release_claim_request(p.identity.as_str(), p.fence)?;
            let url = format!("{base}{prefix}{path}");
            let val = post_json_value(client, base, &url, &body)?;
            check_claim_mutation_outcome("released", &val)?;
            return Ok(MutationOutcome::text(format!("Released claim {scope}.")));
        }
        PendingMutation::ForceClearFinalizer { witness } => {
            let msg = force_clear_finalizer(base, witness)?;
            return Ok(MutationOutcome::text(msg));
        }
        PendingMutation::PromptAttempt {
            witness,
            agent_name,
        } => {
            let p = witness.as_inner();
            let (path, prompt_body) = build_attempt_prompt_request(&p.attempt_id, &p.text)?;
            (path, prompt_body, format!("Sent prompt to {agent_name}."))
        }
        PendingMutation::InterruptAttempt {
            witness,
            agent_name,
        } => {
            let (path, body) = build_attempt_interrupt_request(&witness.as_inner().attempt_id)?;
            (path, body, format!("Interrupted agent {agent_name}."))
        }
        PendingMutation::RevokeToken { witness } => {
            let token_id = &witness.as_inner().token_id;
            let (path, body) = build_revoke_token_request(token_id)?;
            (path, body, format!("Revoked API token {token_id}."))
        }
        PendingMutation::DecidePrApproval { witness } => {
            let p = witness.as_inner();
            let (path, body) = build_decide_pr_approval_request(
                &p.approval_id,
                &p.candidate_id,
                p.approve,
                p.reason.as_deref(),
            )?;
            let label = if p.approve {
                format!("Approved PR gate {}.", p.approval_id)
            } else {
                format!("Rejected PR gate {}.", p.approval_id)
            };
            (path, body, label)
        }
        PendingMutation::ReloadConfig {
            witness: _,
            machine_slot,
            autonomous_reconcile,
            auto_remediate,
            reload_from_disk,
        } => {
            let body = build_reload_config_payload(
                machine_slot.as_ref(),
                *autonomous_reconcile,
                *auto_remediate,
                *reload_from_disk,
            )?;
            let url = format!("{base}{prefix}/config/reload");
            let val = post_json_value(client, base, &url, &body)?;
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
                live_policy,
                ..MutationOutcome::text(message)
            });
        }
        PendingMutation::ApplyRemediation {
            witness: _,
            repository,
            branch,
            revision,
            candidate_id,
            gate_name,
            error_summary,
        } => {
            let payload = build_remediate_apply_payload(
                repository,
                branch,
                revision,
                candidate_id,
                gate_name,
                error_summary,
            )?;
            let url = format!("{base}{prefix}/remediate/apply");
            let val = post_json_value(client, base, &url, &payload)?;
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
            witness,
            min_workers,
            max_workers,
            queue_depth,
            active_workers,
            idle_workers,
            pressure_permille,
        } => {
            let p = witness.as_inner();
            let provider = compute_provider_wire_str(p.provider);
            let input = ComputeScaleInput {
                pool_id: &p.pool_id,
                provider,
                min_workers: *min_workers,
                max_workers: *max_workers,
                queue_depth: *queue_depth,
                active_workers: *active_workers,
                idle_workers: *idle_workers,
                pressure_permille: *pressure_permille,
            };
            validate_compute_scale_input(&input)?;
            let payload = build_compute_scale_payload(&input);
            let url = format!("{base}{prefix}/compute/scale/apply");
            let val = post_json_value(client, base, &url, &payload)?;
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
                    "Compute scale apply complete on {} (applied={applied}, +{provisioned}/-{retired}).",
                    p.pool_id
                ),
            };
            return Ok(MutationOutcome {
                autoscale_decision,
                ..MutationOutcome::text(message)
            });
        }
        PendingMutation::MergeTrainPause { witness, reason } => {
            let effective_reason = reason
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(Some("paused from kiln-cockpit-gui"));
            let req =
                build_merge_train_pause_request(Some(&witness.as_inner().actor), effective_reason);
            let url = format!("{base}{prefix}/merge-train/pause");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text("Merge train paused.".to_owned()));
        }
        PendingMutation::MergeTrainResume { witness } => {
            let req = build_merge_train_resume_request(Some(&witness.as_inner().actor));
            let url = format!("{base}{prefix}/merge-train/resume");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text("Merge train resumed.".to_owned()));
        }
        PendingMutation::MergeTrainDequeue {
            witness, reason, ..
        } => {
            let p = witness.as_inner();
            let req = build_merge_train_dequeue_request(
                p.pr_number,
                Some(&p.actor),
                Some(reason.as_str()),
            );
            let url = format!("{base}{prefix}/merge-train/dequeue");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Dequeued PR #{} from merge train.",
                p.pr_number
            )));
        }
        PendingMutation::MergeTrainFlush { witness, actor } => {
            let msg = flush_merge_train(base, witness, actor.as_deref())?;
            return Ok(MutationOutcome::text(msg));
        }
        PendingMutation::MergeTrainReorder { witness } => {
            let msg = reorder_merge_train(base, witness)?;
            return Ok(MutationOutcome::text(msg));
        }
        PendingMutation::MergeTrainEnqueue {
            witness,
            change_id,
            author,
            last_green_ms,
            touched_paths,
        } => {
            let msg = enqueue_merge_train(
                base,
                witness,
                change_id.as_deref(),
                author,
                *last_green_ms,
                touched_paths,
            )?;
            return Ok(MutationOutcome::text(msg));
        }
        PendingMutation::AdmitWork {
            witness,
            requested_outcome,
            permitted_paths,
            interactive,
        } => {
            let p = witness.as_inner();
            let req = build_admit_work_request(
                p.repository.as_str(),
                &p.title,
                requested_outcome,
                u64::from(p.priority.get()),
                permitted_paths,
                *interactive,
                p.budget_attempts.get(),
            )?;
            let url = format!("{base}{prefix}/work/admit");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Admitted work '{}' on {} (P{}).",
                p.title,
                p.repository,
                p.priority.get()
            )));
        }
        PendingMutation::ReprioritizeWork {
            witness,
            title,
            expected_rv,
        } => {
            let p = witness.as_inner();
            let (path, req) = build_reprioritize_work_typed_cas(
                p.work_id.as_str(),
                u64::from(p.target_priority.get()),
                *expected_rv,
            )?;
            let url = format!("{base}{prefix}{path}");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Reprioritized '{title}' to P{}.",
                p.target_priority.get()
            )));
        }
        PendingMutation::ResetWorkBudget {
            witness,
            title,
            add_attempts,
        } => {
            let (path, req) =
                build_reset_work_budget_typed(witness.as_inner().work_id.as_str(), *add_attempts)?;
            let url = format!("{base}{prefix}{path}");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Added +{add_attempts} attempts to '{title}' budget."
            )));
        }
        PendingMutation::PromoteWorkFleet {
            witness,
            title,
            interactive,
        } => {
            let (path, req) =
                build_promote_work_fleet_typed(witness.as_inner().work_id.as_str(), *interactive)?;
            let url = format!("{base}{prefix}{path}");
            post_json(client, base, &url, &req)?;
            let label = if *interactive {
                format!("Promoted '{title}' to Fleet interactive dispatch.")
            } else {
                format!("Moved '{title}' to Lattice batch dispatch.")
            };
            return Ok(MutationOutcome::text(label));
        }
        PendingMutation::CancelWork {
            witness,
            title,
            reason,
        } => {
            let (path, req) = build_cancel_work_typed(witness.as_inner().work_id.as_str(), reason)?;
            let url = format!("{base}{prefix}{path}");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!("Cancelled work '{title}'.")));
        }
        PendingMutation::SendWindowText { witness } => {
            let p = witness.as_inner();
            let text = p.text.as_deref().unwrap_or("");
            let (path, req) = build_window_send_typed_for_connection(
                p.machine.as_str(),
                p.pane_id.as_str(),
                text,
                connection,
            )?;
            let url = format!("{base}{prefix}{path}");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Sent text to {}:{}.",
                p.machine, p.pane_id
            )));
        }
        PendingMutation::SendWindowKeys { witness, keys } => {
            let p = witness.as_inner();
            let (path, req) = build_window_keys_typed_for_connection(
                p.machine.as_str(),
                p.pane_id.as_str(),
                keys,
                connection,
            )?;
            let url = format!("{base}{prefix}{path}");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Sent keys [{}] to {}:{}.",
                keys.join(" "),
                p.machine,
                p.pane_id
            )));
        }
        PendingMutation::InterruptWindow { witness } => {
            let p = witness.as_inner();
            let (path, body) = build_window_interrupt_request_for_connection(
                p.machine.as_str(),
                p.pane_id.as_str(),
                connection,
            )?;
            (
                path,
                body,
                format!("Interrupted {}:{}.", p.machine, p.pane_id),
            )
        }
        PendingMutation::EnrollProject {
            witness,
            mode,
            expected_rv,
        } => {
            let p = witness.as_inner();
            let req = build_enroll_project_request_cas(
                p.repository.as_str(),
                &p.project,
                p.checkout.as_deref(),
                mode,
                *expected_rv,
            )?;
            let url = format!("{base}{prefix}/projects/enroll");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Enrolled project '{}' ({}, {mode}).",
                p.project, p.repository
            )));
        }
        PendingMutation::RemoveProject {
            witness,
            cancel_queued_work,
            expected_rv,
        } => {
            let repo = witness.as_inner().repository.as_str();
            let req = build_remove_project_request_cas(repo, *cancel_queued_work, *expected_rv)?;
            let url = format!("{base}{prefix}/projects/remove");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Removed dynamic project '{repo}'."
            )));
        }
        PendingMutation::CairnCreate {
            witness,
            request,
            domain,
        } => {
            let p = witness.as_inner();
            let req = build_cairn_create_request(
                p.repository.as_str(),
                p.change_id.as_str(),
                request,
                domain.as_deref(),
            )?;
            let url = format!("{base}{prefix}/cairn/create");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Scaffolded Cairn change '{}' on {}.",
                p.change_id, p.repository
            )));
        }
        PendingMutation::CairnUpdateArtifact {
            witness,
            expected_blake3,
        } => {
            let p = witness.as_inner();
            let req = build_cairn_artifact_request_cas(
                p.repository.as_str(),
                p.change_id.as_str(),
                &p.artifact,
                &p.content,
                expected_blake3.clone(),
            )?;
            let url = format!("{base}{prefix}/cairn/artifact");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Saved Cairn '{}.md' on {} ({}).",
                p.artifact, p.repository, p.change_id
            )));
        }
        PendingMutation::CairnValidate { witness } => {
            let p = witness.as_inner();
            let req = build_cairn_validate_request(p.repository.as_str(), p.change_id.as_str())?;
            let url = format!("{base}{prefix}/cairn/validate");
            let val = post_json_value(client, base, &url, &req)?;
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
                None => format!(
                    "Validated Cairn change '{}' on {}.",
                    p.change_id, p.repository
                ),
            };
            return Ok(MutationOutcome {
                cairn_validation: validation,
                ..MutationOutcome::text(message)
            });
        }
        PendingMutation::CairnDepend { witness } => {
            let p = witness.as_inner();
            let action = if p.add { "add" } else { "remove" };
            let req = build_cairn_depend_request(
                p.repository.as_str(),
                p.change_id.as_str(),
                p.dependency.as_str(),
                action,
            )?;
            let url = format!("{base}{prefix}/cairn/depend");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "{} dependency '{}' on {} ({}).",
                if p.add { "Added" } else { "Removed" },
                p.dependency,
                p.repository,
                p.change_id
            )));
        }
        PendingMutation::CairnPromote {
            witness,
            interactive,
            permitted_paths,
        } => {
            let p = witness.as_inner();
            let req = build_cairn_promote_request(
                p.repository.as_str(),
                p.change_id.as_str(),
                p.priority.get(),
                *interactive,
                permitted_paths,
                p.budget_attempts.get(),
            )?;
            let url = format!("{base}{prefix}/cairn/promote");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Promoted Cairn change '{}' on {} to work queue (P{}).",
                p.change_id,
                p.repository,
                p.priority.get()
            )));
        }
        PendingMutation::CairnArchive { witness, reason } => {
            let p = witness.as_inner();
            let req = build_cairn_archive_request(
                p.repository.as_str(),
                p.change_id.as_str(),
                reason.as_deref(),
            )?;
            let url = format!("{base}{prefix}/cairn/archive");
            post_json(client, base, &url, &req)?;
            return Ok(MutationOutcome::text(format!(
                "Archived Cairn change '{}' on {}.",
                p.change_id, p.repository
            )));
        }
        PendingMutation::RenewSession {
            witness,
            tool,
            lease_minutes,
        } => {
            let resp = renew_session_claims(base, witness, tool.as_deref(), *lease_minutes)?;
            return Ok(MutationOutcome::text(format_renew_session_notice(&resp)));
        }
        PendingMutation::SubmitSlurmJob {
            witness,
            expected_rv,
        } => {
            let job = submit_slurm_job(base, witness, *expected_rv)?;
            return Ok(MutationOutcome::text(format!(
                "Submitted Slurm job {} ({}) on {}.",
                abbreviate_id(&job.correlation_id, 12),
                job.external_ref,
                job.partition,
            )));
        }
        PendingMutation::LaunchSlurmCairnDag { witness } => {
            let wave = launch_slurm_cairn_dag(base, witness)?;
            let message = format_slurm_cairn_dag_launch_notice(&wave);
            return Ok(MutationOutcome {
                slurm_cairn_dag_wave: Some(wave),
                ..MutationOutcome::text(message)
            });
        }
        PendingMutation::CancelSlurmJob {
            witness,
            external_ref,
            reason,
        } => {
            let _ = cancel_slurm_job(base, witness, Some(reason.as_str()))?;
            return Ok(MutationOutcome::text(format!(
                "Cancelled Slurm job {} ({external_ref}).",
                abbreviate_id(&witness.as_inner().job_id, 12),
            )));
        }
        PendingMutation::RegisterHcConnection { witness, request } => {
            let profile = register_hc_connection(base, witness, request)?;
            let msg = format!(
                "Registered hc connection '{}' (@{}).",
                profile.label, profile.owner
            );
            return Ok(MutationOutcome {
                registered_hc_connection: Some(profile),
                ..MutationOutcome::text(msg)
            });
        }
        PendingMutation::RemoveHcConnection {
            witness,
            request,
            label,
        } => {
            let _ = remove_hc_connection(base, witness, request)?;
            let msg = format!("Removed hc connection '{label}' ({}).", request.id);
            return Ok(MutationOutcome {
                removed_hc_connection_id: Some(request.id.as_str().to_owned()),
                ..MutationOutcome::text(msg)
            });
        }
    };
    let url = format!("{base}{prefix}{subpath}");
    post_json(client, base, &url, &payload)?;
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
    let origin = extract_origin(base_url);
    match apply_auth(
        client
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", &origin),
    )
    .send_json(payload)
    {
        Ok(resp) => match resp.into_json::<Value>() {
            Ok(val) => PostJsonFallbackOutcome::Ok(val),
            Err(err) => PostJsonFallbackOutcome::Err(format!("decode {url}: {err}")),
        },
        Err(ureq::Error::Status(400 | 404, _)) => PostJsonFallbackOutcome::Unsupported,
        Err(err) => PostJsonFallbackOutcome::Err(format_ureq_error("POST", url, err)),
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
    connection: &str,
) -> Result<PaneCaptureResult, String> {
    let base = normalize_base_url(base_url);
    let client = agent();
    let ansi_subpath = build_pane_capture_ansi_subpath_for_connection(
        machine,
        pane_id,
        DEFAULT_ANSI_CAPTURE_LINES,
        connection,
    )?;
    let ansi_url = endpoint_url(base, &ansi_subpath);

    let (val, used_ansi_request) =
        match post_json_value_allow_400_404(client, base, &ansi_url, serde_json::json!({})) {
            PostJsonFallbackOutcome::Ok(val) => (val, true),
            PostJsonFallbackOutcome::Unsupported => {
                let legacy_subpath = build_pane_capture_subpath_for_connection(
                    machine,
                    pane_id,
                    DEFAULT_PANE_CAPTURE_LINES,
                    connection,
                )?;
                let legacy_url = endpoint_url(base, &legacy_subpath);
                let val = post_json_value(client, base, &legacy_url, &serde_json::json!({}))
                    .map_err(MutationError::into_message)?;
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

pub fn verify_egglog(base_url: &str, proof: &VerifiedEgglogRemoteProof) -> Result<String, String> {
    let parsed: Value =
        serde_json::from_str(proof.payload()).map_err(|err| format!("Invalid JSON: {err}"))?;
    let client = agent();
    let url = resolve_egglog_url(base_url);
    let origin = extract_origin(&url);
    let out =
        post_json_value(client, &origin, &url, &parsed).map_err(MutationError::into_message)?;
    serde_json::to_string_pretty(&out).map_err(|err| format!("format receipt: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn spawn_one_shot_http(
        status_line: &'static str,
        extra_headers: &'static str,
        body: &'static str,
    ) -> Result<(String, std::thread::JoinHandle<String>), String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind: {e}"))?;
        let addr = listener.local_addr().map_err(|e| format!("addr: {e}"))?;
        let handle = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return String::new();
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut raw = Vec::new();
            let mut chunk = [0u8; 1024];
            let mut expected_total: Option<usize> = None;
            while raw.len() < 16_384 {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Some(slice) = chunk.get(..n) {
                            raw.extend_from_slice(slice);
                        }
                        if expected_total.is_none()
                            && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                        {
                            let header_end = pos.saturating_add(4);
                            let headers = raw
                                .get(..header_end)
                                .map(|b| String::from_utf8_lossy(b).into_owned())
                                .unwrap_or_default();
                            let content_len = headers
                                .lines()
                                .find_map(|line| {
                                    let (k, v) = line.split_once(':')?;
                                    if k.eq_ignore_ascii_case("content-length") {
                                        v.trim().parse::<usize>().ok()
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(0);
                            expected_total = Some(header_end.saturating_add(content_len));
                        }
                        if let Some(total) = expected_total
                            && raw.len() >= total
                        {
                            break;
                        }
                    }
                }
            }
            let req = String::from_utf8_lossy(&raw).into_owned();
            let resp = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            req
        });
        Ok((format!("http://{addr}"), handle))
    }

    #[test]
    fn pass2_trailing_slash_normalization_origin_header_and_error_extraction() -> Result<(), String>
    {
        use crate::core::{
            CallerAuthContext, prove_claim_renew, prove_machine_pause, prove_work_reprioritize,
        };
        use std::collections::BTreeSet;

        let hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let auth = CallerAuthContext::peer_operator("britton@desktop", "desktop");

        // 1. Trailing slash in base_url must NOT emit `//v1/...` or trailing-slash `Origin`.
        let (base, handle) = spawn_one_shot_http(
            "200 OK",
            "",
            r#"{"outcome":"renewed","claim":{"fence":43}}"#,
        )?;
        let trailing_base = format!("{base}/");
        let renew_witness = prove_claim_renew(&auth, hex, 42, true, Some(20_000), 10_000, None)
            .map_err(|b| b.reason())?;
        let outcome = execute_mutation_for_connection(
            &trailing_base,
            &PendingMutation::RenewClaim {
                witness: renew_witness,
                scope: "aspen3 .".to_owned(),
            },
            HC_ALL_CONNECTION_ID,
        );
        let req_raw = handle.join().unwrap_or_default();
        assert!(
            req_raw.starts_with(&format!("POST /v1/claims/{hex}/renew HTTP/1.1")),
            "unexpected request line: {req_raw}"
        );
        assert!(
            req_raw
                .to_ascii_lowercase()
                .contains(&format!("origin: {}", base.to_ascii_lowercase())),
            "missing normalized Origin header: {req_raw}"
        );
        assert!(
            req_raw.contains(r#""lease_minutes":30"#),
            "whole-machine scope must send 30m cap: {req_raw}"
        );
        assert!(outcome.is_ok(), "expected ok renewal, got {outcome:?}");
        if let Ok(ok) = outcome {
            assert!(ok.message.contains("42 -> 43"), "got {}", ok.message);
        }

        // 2. HTTP 200 non-renewed ClaimOutcome (`stale_fence`) is rejected instead of silent success.
        let (base2, handle2) = spawn_one_shot_http(
            "200 OK",
            "",
            r#"{"outcome":{"stale_fence":{"expected":42,"current":44}}}"#,
        )?;
        let renew_witness2 = prove_claim_renew(&auth, hex, 42, true, Some(20_000), 10_000, None)
            .map_err(|b| b.reason())?;
        let err = execute_mutation_for_connection(
            &base2,
            &PendingMutation::RenewClaim {
                witness: renew_witness2,
                scope: "onixresearch/kiln .".to_owned(),
            },
            HC_ALL_CONNECTION_ID,
        );
        let _ = handle2.join();
        assert!(err.is_err());
        if let Err(e) = err {
            assert!(e.into_message().contains("stale_fence"));
        }

        // 3. HTTP 400 extracts clean `{"error":"...","code":"..."}` instead of raw JSON dump.
        let (base3, handle3) = spawn_one_shot_http(
            "400 Bad Request",
            "",
            r#"{"error":"pause reason is required","code":"fleet_body"}"#,
        )?;
        let pause_witness =
            prove_machine_pause(&auth, "aspen3", &[], &BTreeSet::new()).map_err(|b| b.reason())?;
        let err_400 = pause_machine(&base3, &pause_witness, "maintenance");
        let _ = handle3.join();
        assert!(err_400.is_err());
        if let Err(e) = err_400 {
            let msg = e.into_message();
            assert!(
                msg.contains("pause reason is required [fleet_body]"),
                "got {msg}"
            );
            assert!(!msg.contains(r#"{"error":"#), "raw JSON leaked: {msg}");
        }

        // 4. HTTP 409 Conflict classifies into typed MutationError::Conflict(FleetCas).
        let (base4, handle4) = spawn_one_shot_http(
            "409 Conflict",
            "",
            r#"{"code":"fleet_cas_conflict","error":"stale resource version","current_rv":99}"#,
        )?;
        let reprio_witness = prove_work_reprioritize(&auth, hex, "onixresearch/kiln", 50, 80)
            .map_err(|b| b.reason())?;
        let err_409 = execute_mutation_for_connection(
            &base4,
            &PendingMutation::ReprioritizeWork {
                witness: reprio_witness,
                title: "fix".to_owned(),
                expected_rv: Some(90),
            },
            HC_ALL_CONNECTION_ID,
        );
        let _ = handle4.join();
        assert!(matches!(err_409, Err(MutationError::Conflict(_))));
        Ok(())
    }

    #[test]
    fn pass5_watch_410_400_304_etag_and_offline_recovery() -> Result<(), String> {
        // 1. 410 Gone -> WatchPollBatch { resync_required: true, head_rv: 500 }
        let (base1, h1) = spawn_one_shot_http(
            "410 Gone",
            "",
            r#"{"code":"resync_required","current_head_rv":500}"#,
        )?;
        let batch_410 = poll_watch(&base1, 10)?;
        let _ = h1.join();
        assert!(batch_410.resync_required);
        assert_eq!(batch_410.head_rv, 500);

        // 2. 400 fleet_watch_cursor_ahead -> WatchPollBatch { resync_required: true }
        let (base2, h2) = spawn_one_shot_http(
            "400 Bad Request",
            "",
            r#"{"error":"cursor rv 9999 exceeds current head rv 12","code":"fleet_watch_cursor_ahead"}"#,
        )?;
        let batch_400 = poll_watch(&base2, 9999)?;
        let _ = h2.join();
        assert!(batch_400.resync_required);

        // 3. Conditional GET with ETag -> 304 Not Modified preserves cache cleanly.
        let (base3, h3) = spawn_one_shot_http("304 Not Modified", "ETag: \"hc-rv-1\"\r\n", "")?;
        let mut cache = EtagCache::new();
        cache.record(format!("{base3}/v1/hc/connections"), "\"hc-rv-1\"");
        let res_304 = fetch_hc_connections(&base3, &mut cache)?;
        let req3 = h3.join().unwrap_or_default();
        assert!(
            req3.to_ascii_lowercase()
                .contains("if-none-match: \"hc-rv-1\"")
        );
        assert!(res_304.is_not_modified());

        // 4. Offline connection-refused returns clean `dispatch_state = "unreachable"` + error,
        //    and does not panic.
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind: {e}"))?;
        let closed_addr = listener.local_addr().map_err(|e| format!("addr: {e}"))?;
        drop(listener);
        let offline = fetch_snapshot(&format!("http://{closed_addr}"));
        assert_eq!(offline.dispatch_state, "unreachable");
        assert!(offline.error.is_some());
        assert_eq!(offline.observed_at_ms, 0);
        Ok(())
    }
}
