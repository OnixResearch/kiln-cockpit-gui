//! Fleet window, pane, and `hc` connection read endpoints.

const MAX_MACHINE_PANES: usize = 4_096;

/// Decoded fleet terminal windows batch (`panes`, `pane_meta`).
pub type WindowsBatch = (
    Vec<crate::core::PaneRow>,
    std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
);

pub(crate) fn fetch_panes_for_machines(
    agent: &ureq::Agent,
    base_url: &str,
    prefix: &str,
    machines: &[crate::core::MachineRow],
    connection: &str,
) -> WindowsBatch {
    let mut panes = Vec::with_capacity(machines.len().min(MAX_MACHINE_PANES));
    let mut pane_meta = std::collections::BTreeMap::new();
    for machine in machines {
        if machine.health == "available"
            && let Ok(subpath) =
                crate::core::build_machine_windows_subpath(&machine.name, connection)
            && let Ok(win_val) =
                crate::client::wire::fetch_json(agent, &format!("{base_url}{prefix}{subpath}"))
        {
            for pane in crate::core::parse_windows_json(&machine.name, &win_val) {
                if panes.len() >= MAX_MACHINE_PANES {
                    break;
                }
                panes.push(pane);
            }
            for meta in crate::core::parse_windows_meta_json(&machine.name, &win_val) {
                if pane_meta.len() >= MAX_MACHINE_PANES {
                    break;
                }
                let key = crate::core::pane_meta_key(&meta.machine, &meta.pane_id);
                pane_meta.insert(key, meta);
            }
        }
    }
    (panes, pane_meta)
}

/// Conditional `GET {prefix}/hc/connections` with `If-None-Match` / `304 Not Modified`,
/// falling back gracefully to a synthetic `"all"` profile on HTTP `404` (older servers).
pub fn fetch_hc_connections(
    base_url: &str,
    cache: &mut crate::core::EtagCache,
) -> Result<crate::core::FetchOutcome<kiln_fleet_core::wire_types::HcConnectionsListResponse>, String>
{
    let url = crate::client::base::endpoint_url(base_url, "/hc/connections");
    let mut req = crate::client::base::apply_auth(crate::client::base::agent().get(&url));
    if let Some(etag) = cache.get(&url) {
        req = req.set("If-None-Match", etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            if resp.status() == 304 {
                return Ok(crate::core::FetchOutcome::NotModified);
            }
            let val = resp
                .into_json::<serde_json::Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            crate::core::parse_hc_connections_json(&val)
                .map(crate::core::FetchOutcome::Modified)
                .ok_or_else(|| format!("decode {url}: unexpected hc connections payload"))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            Ok(crate::core::FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Ok(crate::core::FetchOutcome::Modified(
            crate::core::synthetic_all_hc_connections_response(),
        )),
        Err(err) => Err(crate::client::wire::format_ureq_error("GET", &url, err)),
    }
}

pub(crate) fn fetch_hc_connections_global(
    base_url: &str,
) -> Option<crate::core::FetchOutcome<kiln_fleet_core::wire_types::HcConnectionsListResponse>> {
    let mut guard = crate::client::base::etag_cache().lock().ok()?;
    crate::client::fetch_hc_connections(base_url, &mut guard).ok()
}

/// Conditional `GET {prefix}/windows` (when `connection == "all"`) or
/// `GET {prefix}/windows?connection=<id>` backed by `cache` (`If-None-Match` / `304 Not Modified`).
pub fn fetch_windows_for_connection(
    base_url: &str,
    connection: &str,
    cache: &mut crate::core::EtagCache,
) -> Result<crate::core::FetchOutcome<WindowsBatch>, String> {
    let subpath = crate::core::build_windows_list_subpath(connection)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let mut req = crate::client::base::apply_auth(crate::client::base::agent().get(&url));
    if let Some(etag) = cache.get(&url) {
        req = req.set("If-None-Match", etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            if resp.status() == 304 {
                return Ok(crate::core::FetchOutcome::NotModified);
            }
            let val = resp
                .into_json::<serde_json::Value>()
                .map_err(|err| format!("decode {url}: {err}"))?;
            crate::core::parse_bulk_windows_json(&val)
                .map(crate::core::FetchOutcome::Modified)
                .ok_or_else(|| format!("decode {url}: unexpected bulk windows payload"))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                cache.record(&url, etag);
            }
            Ok(crate::core::FetchOutcome::NotModified)
        }
        Err(err) => Err(crate::client::wire::format_ureq_error("GET", &url, err)),
    }
}

/// Fetch panes immediately for a newly selected `hc` connection, bypassing cached ETags
/// so switching connection chips always replaces the viewport with fresh panes.
pub fn fetch_panes_for_connection_fresh(
    base_url: &str,
    connection: &str,
    machines: &[crate::core::MachineRow],
) -> Result<crate::client::WindowsBatch, String> {
    let base = crate::core::normalize_base_url(base_url);
    let mut fresh_cache = crate::core::EtagCache::new();
    match crate::client::fetch_windows_for_connection(base, connection, &mut fresh_cache) {
        Ok(crate::core::FetchOutcome::Modified(pair)) => {
            if let Ok(subpath) = crate::core::build_windows_list_subpath(connection) {
                let url = crate::client::base::endpoint_url(base, &subpath);
                if let Some(etag) = fresh_cache.get(&url) {
                    crate::client::base::store_etag_for(&url, etag);
                }
            }
            Ok(pair)
        }
        Ok(crate::core::FetchOutcome::NotModified) => {
            Ok((Vec::new(), std::collections::BTreeMap::new()))
        }
        Err(_) => {
            let prefix = crate::core::api_prefix(base);
            Ok(fetch_panes_for_machines(
                crate::client::base::agent(),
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
pub(crate) fn fetch_windows(
    agent: &ureq::Agent,
    base_url: &str,
    prefix: &str,
    machines: &[crate::core::MachineRow],
    connection: &str,
) -> crate::core::FetchOutcome<WindowsBatch> {
    let outcome = crate::client::base::etag_cache()
        .lock()
        .ok()
        .and_then(|mut guard| fetch_windows_for_connection(base_url, connection, &mut guard).ok());
    match outcome {
        Some(crate::core::FetchOutcome::NotModified) => crate::core::FetchOutcome::NotModified,
        Some(crate::core::FetchOutcome::Modified(pair)) => {
            crate::core::FetchOutcome::Modified(pair)
        }
        None => crate::core::FetchOutcome::Modified(fetch_panes_for_machines(
            agent, base_url, prefix, machines, connection,
        )),
    }
}
