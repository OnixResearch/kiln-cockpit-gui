//! Native `ureq` off-thread HTTP/SSE transport implementation.

use std::io::BufRead;

const MAX_SSE_EVENT_LINES: usize = 128;

fn format_ureq_error(method: &str, url: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            crate::core::format_http_status_error(method, url, code, &body)
        }
        ureq::Error::Transport(transport) => {
            crate::core::format_transport_error_message(method, url, &transport.to_string())
        }
    }
}

fn map_post_status_error(
    url: &str,
    code: u16,
    resp: ureq::Response,
) -> crate::client::base::MutationError {
    let detail = resp.into_string().unwrap_or_default();
    if let Some(banner) = crate::core::classify_conflict_response(code, &detail) {
        return crate::client::base::MutationError::Conflict(banner);
    }
    crate::client::base::MutationError::Message(crate::core::format_http_status_error(
        "POST", url, code, &detail,
    ))
}

fn build_json_post(url: &str, origin: &str) -> ureq::Request {
    crate::client::base::apply_auth(
        crate::client::base::agent()
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", origin),
    )
}

fn worker_closed_msg() -> String {
    "background HTTP worker closed".to_owned()
}

fn get_conditional_raw(
    url: &str,
    etag: Option<&str>,
) -> Result<(crate::core::FetchOutcome<ureq::Response>, Option<String>), crate::client::wire::ConditionalGetError>
{
    let mut req = crate::client::base::apply_auth(crate::client::base::agent().get(url));
    if let Some(tag) = etag {
        req = req.set("If-None-Match", tag);
    }
    match req.call() {
        Ok(resp) => {
            let new_etag = resp.header("ETag").map(ToOwned::to_owned);
            if resp.status() == 304 {
                Ok((crate::core::FetchOutcome::NotModified, new_etag))
            } else {
                Ok((crate::core::FetchOutcome::Modified(resp), new_etag))
            }
        }
        Err(ureq::Error::Status(304, resp)) => Ok((
            crate::core::FetchOutcome::NotModified,
            resp.header("ETag").map(ToOwned::to_owned),
        )),
        Err(ureq::Error::Status(404, _)) => Err(crate::client::wire::ConditionalGetError::NotFound),
        Err(err) => Err(crate::client::wire::ConditionalGetError::Other(
            format_ureq_error("GET", url, err),
        )),
    }
}

pub(crate) async fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
    let owned = url.to_owned();
    crate::boot::run_blocking_io(move || {
        let resp = crate::client::base::apply_auth(crate::client::base::agent().get(&owned))
            .call()
            .map_err(|err| format_ureq_error("GET", &owned, err))?;
        resp.into_json::<serde_json::Value>()
            .map_err(|err| format!("decode {owned}: {err}"))
    })
    .await
    .unwrap_or_else(|| Err(worker_closed_msg()))
}

pub(crate) async fn fetch_json_optional_404(url: &str) -> Result<Option<serde_json::Value>, String> {
    let owned = url.to_owned();
    crate::boot::run_blocking_io(move || {
        match crate::client::base::apply_auth(crate::client::base::agent().get(&owned)).call() {
            Ok(resp) => resp
                .into_json::<serde_json::Value>()
                .map(Some)
                .map_err(|err| format!("decode {owned}: {err}")),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(err) => Err(format_ureq_error("GET", &owned, err)),
        }
    })
    .await
    .unwrap_or_else(|| Err(worker_closed_msg()))
}

pub(crate) async fn fetch_text_conditional(
    url: &str,
) -> Result<crate::core::FetchOutcome<String>, crate::client::wire::ConditionalGetError> {
    let owned = url.to_owned();
    let cached = crate::client::base::cached_etag_for(url);
    let result = crate::boot::run_blocking_io(move || {
        let (outcome, new_etag) = get_conditional_raw(&owned, cached.as_deref())?;
        let mapped = match outcome {
            crate::core::FetchOutcome::NotModified => crate::core::FetchOutcome::NotModified,
            crate::core::FetchOutcome::Modified(resp) => resp
                .into_string()
                .map(crate::core::FetchOutcome::Modified)
                .map_err(|err| {
                    crate::client::wire::ConditionalGetError::Other(format!("decode {owned}: {err}"))
                })?,
        };
        Ok((mapped, new_etag))
    })
    .await
    .unwrap_or_else(|| Err(crate::client::wire::ConditionalGetError::Other(worker_closed_msg())))?;
    if let Some(tag) = &result.1 {
        crate::client::base::store_etag_for(url, tag);
    }
    Ok(result.0)
}

pub(crate) async fn fetch_json_with_etag(
    url: &str,
    etag: Option<&str>,
) -> Result<crate::client::wire::EtagJsonResponse, crate::client::wire::ConditionalGetError> {
    let owned = url.to_owned();
    let owned_etag = etag.map(ToOwned::to_owned);
    crate::boot::run_blocking_io(move || {
        let (outcome, new_etag) = get_conditional_raw(&owned, owned_etag.as_deref())?;
        let mapped = match outcome {
            crate::core::FetchOutcome::NotModified => crate::core::FetchOutcome::NotModified,
            crate::core::FetchOutcome::Modified(resp) => resp
                .into_json::<serde_json::Value>()
                .map(crate::core::FetchOutcome::Modified)
                .map_err(|err| {
                    crate::client::wire::ConditionalGetError::Other(format!("decode {owned}: {err}"))
                })?,
        };
        Ok(crate::client::wire::EtagJsonResponse {
            outcome: mapped,
            new_etag,
        })
    })
    .await
    .unwrap_or_else(|| Err(crate::client::wire::ConditionalGetError::Other(worker_closed_msg())))
}

pub(crate) async fn fetch_watch_text(
    url: &str,
) -> Result<crate::client::wire::WatchHttpResponse, String> {
    let owned = url.to_owned();
    crate::boot::run_blocking_io(move || {
        match crate::client::base::apply_auth(crate::client::base::agent().get(&owned)).call() {
            Ok(resp) => resp
                .into_string()
                .map(crate::client::wire::WatchHttpResponse::Body)
                .map_err(|err| format!("decode {owned}: {err}")),
            Err(ureq::Error::Status(410 | 400, resp)) => Ok(
                crate::client::wire::WatchHttpResponse::ResyncBody(
                    resp.into_string().unwrap_or_default(),
                ),
            ),
            Err(err) => Err(format_ureq_error("GET", &owned, err)),
        }
    })
    .await
    .unwrap_or_else(|| Err(worker_closed_msg()))
}

pub(crate) async fn post_json_value(
    base_url: &str,
    url: &str,
    body_json: String,
) -> Result<serde_json::Value, crate::client::base::MutationError> {
    let origin = crate::core::extract_origin(base_url);
    let owned_url = url.to_owned();
    crate::boot::run_blocking_io(move || match build_json_post(&owned_url, &origin).send_string(&body_json) {
        Ok(resp) => resp.into_json::<serde_json::Value>().map_err(|err| {
            crate::client::base::MutationError::Message(format!("decode {owned_url}: {err}"))
        }),
        Err(ureq::Error::Status(code, resp)) => Err(map_post_status_error(&owned_url, code, resp)),
        Err(err) => Err(crate::client::base::MutationError::Message(
            format_ureq_error("POST", &owned_url, err),
        )),
    })
    .await
    .unwrap_or_else(|| Err(crate::client::base::MutationError::Message(worker_closed_msg())))
}

pub(crate) async fn post_json(
    base_url: &str,
    url: &str,
    body_json: String,
) -> Result<(), crate::client::base::MutationError> {
    let origin = crate::core::extract_origin(base_url);
    let owned_url = url.to_owned();
    crate::boot::run_blocking_io(move || match build_json_post(&owned_url, &origin).send_string(&body_json) {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, resp)) => Err(map_post_status_error(&owned_url, code, resp)),
        Err(err) => Err(crate::client::base::MutationError::Message(
            format_ureq_error("POST", &owned_url, err),
        )),
    })
    .await
    .unwrap_or_else(|| Err(crate::client::base::MutationError::Message(worker_closed_msg())))
}

pub(crate) async fn post_json_value_allow_400_404(
    base_url: &str,
    url: &str,
    body_json: String,
) -> crate::client::wire::PostJsonFallbackOutcome {
    let origin = crate::core::extract_origin(base_url);
    let owned_url = url.to_owned();
    crate::boot::run_blocking_io(move || match build_json_post(&owned_url, &origin).send_string(&body_json) {
        Ok(resp) => match resp.into_json::<serde_json::Value>() {
            Ok(val) => crate::client::wire::PostJsonFallbackOutcome::Ok(val),
            Err(err) => crate::client::wire::PostJsonFallbackOutcome::Err(format!(
                "decode {owned_url}: {err}"
            )),
        },
        Err(ureq::Error::Status(400 | 404, _)) => {
            crate::client::wire::PostJsonFallbackOutcome::Unsupported
        }
        Err(err) => crate::client::wire::PostJsonFallbackOutcome::Err(format_ureq_error(
            "POST",
            &owned_url,
            err,
        )),
    })
    .await
    .unwrap_or_else(|| crate::client::wire::PostJsonFallbackOutcome::Err(worker_closed_msg()))
}

pub(crate) async fn wait_next_sse_event(url: &str) -> Result<String, String> {
    let owned = url.to_owned();
    crate::boot::run_blocking_io(move || {
        let resp = crate::client::base::apply_auth(
            crate::client::base::sse_agent()
                .get(&owned)
                .set("Accept", "text/event-stream"),
        )
        .call()
        .map_err(|err| format_ureq_error("SSE", &owned, err))?;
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
                if matches!(
                    event_name.as_str(),
                    crate::sse::SSE_EVENT_MANTLE_STATUS
                        | crate::sse::SSE_EVENT_FLEET_PULSE
                        | crate::sse::SSE_EVENT_FLEET_SUMMARY
                        | crate::sse::SSE_EVENT_HEARTBEAT
                ) {
                    return Ok(format!("event: {event_name}\n{trimmed}\n\n"));
                }
                return Ok(event_name);
            }
        }
        Err("SSE frame cap exceeded".to_owned())
    })
    .await
    .unwrap_or_else(|| Err(worker_closed_msg()))
}
