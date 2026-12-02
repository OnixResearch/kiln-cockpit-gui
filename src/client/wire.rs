//! Low-level HTTP JSON/text GET and POST helpers with ETag and 409 conflict handling.

pub(crate) enum ConditionalGetError {
    NotFound,
    Other(String),
}

pub(crate) enum PostJsonFallbackOutcome {
    Ok(serde_json::Value),
    Unsupported,
    Err(String),
}

pub(crate) fn format_ureq_error(method: &str, url: &str, err: ureq::Error) -> String {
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

pub(crate) fn fetch_json(agent: &ureq::Agent, url: &str) -> Result<serde_json::Value, String> {
    let resp = crate::client::base::apply_auth(agent.get(url))
        .call()
        .map_err(|err| format_ureq_error("GET", url, err))?;
    resp.into_json::<serde_json::Value>()
        .map_err(|err| format!("decode {url}: {err}"))
}

pub(crate) fn fetch_text_conditional(
    agent: &ureq::Agent,
    url: &str,
) -> Result<crate::core::FetchOutcome<String>, ConditionalGetError> {
    let mut req = crate::client::base::apply_auth(agent.get(url));
    if let Some(etag) = crate::client::base::cached_etag_for(url) {
        req = req.set("If-None-Match", &etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                crate::client::base::store_etag_for(url, etag);
            }
            if resp.status() == 304 {
                return Ok(crate::core::FetchOutcome::NotModified);
            }
            resp.into_string()
                .map(crate::core::FetchOutcome::Modified)
                .map_err(|err| ConditionalGetError::Other(format!("decode {url}: {err}")))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                crate::client::base::store_etag_for(url, etag);
            }
            Ok(crate::core::FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Err(ConditionalGetError::NotFound),
        Err(err) => Err(ConditionalGetError::Other(format_ureq_error(
            "GET", url, err,
        ))),
    }
}

pub(crate) fn fetch_json_conditional(
    agent: &ureq::Agent,
    url: &str,
) -> Result<crate::core::FetchOutcome<serde_json::Value>, ConditionalGetError> {
    let mut req = crate::client::base::apply_auth(agent.get(url));
    if let Some(etag) = crate::client::base::cached_etag_for(url) {
        req = req.set("If-None-Match", &etag);
    }
    match req.call() {
        Ok(resp) => {
            if let Some(etag) = resp.header("ETag") {
                crate::client::base::store_etag_for(url, etag);
            }
            if resp.status() == 304 {
                return Ok(crate::core::FetchOutcome::NotModified);
            }
            resp.into_json::<serde_json::Value>()
                .map(crate::core::FetchOutcome::Modified)
                .map_err(|err| ConditionalGetError::Other(format!("decode {url}: {err}")))
        }
        Err(ureq::Error::Status(304, resp)) => {
            if let Some(etag) = resp.header("ETag") {
                crate::client::base::store_etag_for(url, etag);
            }
            Ok(crate::core::FetchOutcome::NotModified)
        }
        Err(ureq::Error::Status(404, _)) => Err(ConditionalGetError::NotFound),
        Err(err) => Err(ConditionalGetError::Other(format_ureq_error(
            "GET", url, err,
        ))),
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

pub(crate) fn post_json_value<T: serde::Serialize>(
    agent: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<serde_json::Value, crate::client::base::MutationError> {
    let origin = crate::core::extract_origin(base_url);
    let req = crate::client::base::apply_auth(
        agent
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", &origin),
    );
    match req.send_json(payload) {
        Ok(resp) => resp.into_json::<serde_json::Value>().map_err(|err| {
            crate::client::base::MutationError::Message(format!("decode {url}: {err}"))
        }),
        Err(ureq::Error::Status(code, resp)) => Err(map_post_status_error(url, code, resp)),
        Err(err) => Err(crate::client::base::MutationError::Message(
            format_ureq_error("POST", url, err),
        )),
    }
}

pub(crate) fn post_json<T: serde::Serialize>(
    agent: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<(), crate::client::base::MutationError> {
    let origin = crate::core::extract_origin(base_url);
    let req = crate::client::base::apply_auth(
        agent
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", &origin),
    );
    match req.send_json(payload) {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, resp)) => Err(map_post_status_error(url, code, resp)),
        Err(err) => Err(crate::client::base::MutationError::Message(
            format_ureq_error("POST", url, err),
        )),
    }
}

pub(crate) fn post_json_value_allow_400_404(
    agent: &ureq::Agent,
    base_url: &str,
    url: &str,
    payload: serde_json::Value,
) -> PostJsonFallbackOutcome {
    let origin = crate::core::extract_origin(base_url);
    let req = crate::client::base::apply_auth(
        agent
            .post(url)
            .set("Content-Type", "application/json")
            .set("Origin", &origin),
    );
    match req.send_json(payload) {
        Ok(resp) => match resp.into_json::<serde_json::Value>() {
            Ok(val) => PostJsonFallbackOutcome::Ok(val),
            Err(err) => PostJsonFallbackOutcome::Err(format!("decode {url}: {err}")),
        },
        Err(ureq::Error::Status(400 | 404, _)) => PostJsonFallbackOutcome::Unsupported,
        Err(err) => PostJsonFallbackOutcome::Err(format_ureq_error("POST", url, err)),
    }
}
