//! Fleet window, pane, and `hc` connection read endpoints.

const MAX_MACHINE_PANES: usize = 4_096;

/// Decoded fleet terminal windows batch (`panes`, `pane_meta`).
pub type WindowsBatch = (
    Vec<crate::core::PaneRow>,
    std::collections::BTreeMap<String, crate::core::HerdrPaneMeta>,
);

pub(crate) async fn fetch_panes_for_machines(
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
                crate::client::wire::fetch_json(&format!("{base_url}{prefix}{subpath}")).await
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
pub async fn fetch_hc_connections(
    base_url: &str,
    cache: &mut crate::core::EtagCache,
) -> Result<crate::core::FetchOutcome<kiln_fleet_core::wire_types::HcConnectionsListResponse>, String>
{
    let url = crate::client::base::endpoint_url(base_url, "/hc/connections");
    let cached = cache.get(&url).map(ToOwned::to_owned);
    match crate::client::wire::fetch_json_with_etag(&url, cached.as_deref()).await {
        Ok(reply) => {
            if let Some(etag) = reply.new_etag {
                cache.record(&url, &etag);
            }
            match reply.outcome {
                crate::core::FetchOutcome::NotModified => Ok(crate::core::FetchOutcome::NotModified),
                crate::core::FetchOutcome::Modified(val) => {
                    crate::core::parse_hc_connections_json(&val)
                        .map(crate::core::FetchOutcome::Modified)
                        .ok_or_else(|| format!("decode {url}: unexpected hc connections payload"))
                }
            }
        }
        Err(crate::client::wire::ConditionalGetError::NotFound) => {
            Ok(crate::core::FetchOutcome::Modified(
                crate::core::synthetic_all_hc_connections_response(),
            ))
        }
        Err(crate::client::wire::ConditionalGetError::Other(err)) => Err(err),
    }
}

pub(crate) async fn fetch_hc_connections_global(
    base_url: &str,
) -> Option<crate::core::FetchOutcome<kiln_fleet_core::wire_types::HcConnectionsListResponse>> {
    let url = crate::client::base::endpoint_url(base_url, "/hc/connections");
    let cached = crate::client::base::cached_etag_for(&url);
    match crate::client::wire::fetch_json_with_etag(&url, cached.as_deref()).await {
        Ok(reply) => {
            if let Some(etag) = &reply.new_etag {
                crate::client::base::store_etag_for(&url, etag);
            }
            match reply.outcome {
                crate::core::FetchOutcome::NotModified => {
                    Some(crate::core::FetchOutcome::NotModified)
                }
                crate::core::FetchOutcome::Modified(val) => {
                    crate::core::parse_hc_connections_json(&val)
                        .map(crate::core::FetchOutcome::Modified)
                }
            }
        }
        Err(crate::client::wire::ConditionalGetError::NotFound) => Some(
            crate::core::FetchOutcome::Modified(crate::core::synthetic_all_hc_connections_response()),
        ),
        Err(crate::client::wire::ConditionalGetError::Other(_)) => None,
    }
}

/// Conditional `GET {prefix}/windows` (when `connection == "all"`) or
/// `GET {prefix}/windows?connection=<id>` backed by `cache` (`If-None-Match` / `304 Not Modified`).
pub async fn fetch_windows_for_connection(
    base_url: &str,
    connection: &str,
    cache: &mut crate::core::EtagCache,
) -> Result<crate::core::FetchOutcome<WindowsBatch>, String> {
    let subpath = crate::core::build_windows_list_subpath(connection)?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let cached = cache.get(&url).map(ToOwned::to_owned);
    match crate::client::wire::fetch_json_with_etag(&url, cached.as_deref()).await {
        Ok(reply) => {
            if let Some(etag) = reply.new_etag {
                cache.record(&url, &etag);
            }
            match reply.outcome {
                crate::core::FetchOutcome::NotModified => Ok(crate::core::FetchOutcome::NotModified),
                crate::core::FetchOutcome::Modified(val) => {
                    crate::core::parse_bulk_windows_json(&val)
                        .map(crate::core::FetchOutcome::Modified)
                        .ok_or_else(|| format!("decode {url}: unexpected bulk windows payload"))
                }
            }
        }
        Err(crate::client::wire::ConditionalGetError::NotFound) => {
            Err(format!("GET {url}: HTTP 404"))
        }
        Err(crate::client::wire::ConditionalGetError::Other(err)) => Err(err),
    }
}

/// Fetch panes immediately for a newly selected `hc` connection, bypassing cached ETags
/// so switching connection chips always replaces the viewport with fresh panes.
pub async fn fetch_panes_for_connection_fresh(
    base_url: &str,
    connection: &str,
    machines: &[crate::core::MachineRow],
) -> Result<crate::client::WindowsBatch, String> {
    let base = crate::core::normalize_base_url(base_url);
    let mut fresh_cache = crate::core::EtagCache::new();
    match fetch_windows_for_connection(base, connection, &mut fresh_cache).await {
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
            Ok(fetch_panes_for_machines(base, prefix, machines, connection).await)
        }
    }
}

async fn try_fetch_bulk_windows(
    base_url: &str,
    connection: &str,
) -> Option<crate::core::FetchOutcome<WindowsBatch>> {
    let subpath = crate::core::build_windows_list_subpath(connection).ok()?;
    let url = crate::client::base::endpoint_url(base_url, &subpath);
    let cached = crate::client::base::cached_etag_for(&url);
    let reply = crate::client::wire::fetch_json_with_etag(&url, cached.as_deref())
        .await
        .ok()?;
    if let Some(etag) = &reply.new_etag {
        crate::client::base::store_etag_for(&url, etag);
    }
    match reply.outcome {
        crate::core::FetchOutcome::NotModified => Some(crate::core::FetchOutcome::NotModified),
        crate::core::FetchOutcome::Modified(val) => {
            crate::core::parse_bulk_windows_json(&val).map(crate::core::FetchOutcome::Modified)
        }
    }
}

/// Fetch fleet terminal windows for `connection` via bulk `GET /v1/windows[?connection=<id>]`
/// (with `ETag`/`304`), falling back transparently to per-machine `/v1/machines/{m}/windows`
/// on HTTP `404` or transport/decode error.
pub(crate) async fn fetch_windows(
    base_url: &str,
    prefix: &str,
    machines: &[crate::core::MachineRow],
    connection: &str,
) -> crate::core::FetchOutcome<WindowsBatch> {
    if let Some(outcome) = try_fetch_bulk_windows(base_url, connection).await {
        return outcome;
    }
    crate::core::FetchOutcome::Modified(
        fetch_panes_for_machines(base_url, prefix, machines, connection).await,
    )
}
