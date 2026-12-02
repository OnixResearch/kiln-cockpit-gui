//! Browser `fetch` HTTP transport for `wasm32-unknown-unknown`.

use wasm_bindgen::JsCast;

struct WebHttpReply {
    status: u16,
    etag: Option<String>,
    body: String,
}

fn format_js_error(val: &wasm_bindgen::JsValue) -> String {
    val.as_string()
        .or_else(|| {
            js_sys::Reflect::get(val, &wasm_bindgen::JsValue::from_str("message"))
                .ok()
                .and_then(|v| v.as_string())
        })
        .unwrap_or_else(|| format!("{val:?}"))
}

async fn send_web_request(
    method: &str,
    url: &str,
    etag: Option<&str>,
    json_body: Option<&str>,
) -> Result<WebHttpReply, String> {
    let window = web_sys::window().ok_or_else(|| "browser window unavailable".to_owned())?;
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_mode(web_sys::RequestMode::Cors);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let headers = web_sys::Headers::new()
        .map_err(|err| format!("build request headers: {}", format_js_error(&err)))?;
    if let Some(auth) = crate::client::base::auth_header_value() {
        headers
            .set("Authorization", &auth)
            .map_err(|err| format!("set Authorization header: {}", format_js_error(&err)))?;
    }
    if let Some(tag) = etag {
        headers
            .set("If-None-Match", tag)
            .map_err(|err| format!("set If-None-Match header: {}", format_js_error(&err)))?;
    }
    if let Some(body) = json_body {
        headers
            .set("Content-Type", "application/json")
            .map_err(|err| format!("set Content-Type header: {}", format_js_error(&err)))?;
        init.set_body(&wasm_bindgen::JsValue::from_str(body));
    }
    init.set_headers(headers.as_ref());
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|err| {
        crate::core::format_transport_error_message(method, url, &format_js_error(&err))
    })?;
    let js_resp = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|err| {
            crate::core::format_transport_error_message(method, url, &format_js_error(&err))
        })?;
    let resp: web_sys::Response = js_resp
        .dyn_into()
        .map_err(|_| format!("{method} {url}: unexpected fetch response object"))?;
    let status = resp.status();
    let resp_etag = resp.headers().get("ETag").ok().flatten();
    let text_promise = resp
        .text()
        .map_err(|err| format!("read response text {url}: {}", format_js_error(&err)))?;
    let text_val = wasm_bindgen_futures::JsFuture::from(text_promise)
        .await
        .map_err(|err| format!("decode response text {url}: {}", format_js_error(&err)))?;
    let body = text_val.as_string().unwrap_or_default();
    Ok(WebHttpReply {
        status,
        etag: resp_etag,
        body,
    })
}

fn is_success(status: u16) -> bool {
    (200..300).contains(&status)
}

fn map_post_error(url: &str, status: u16, body: &str) -> crate::client::base::MutationError {
    if let Some(banner) = crate::core::classify_conflict_response(status, body) {
        return crate::client::base::MutationError::Conflict(banner);
    }
    crate::client::base::MutationError::Message(crate::core::format_http_status_error(
        "POST", url, status, body,
    ))
}

pub(crate) async fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
    let reply = send_web_request("GET", url, None, None).await?;
    if !is_success(reply.status) {
        return Err(crate::core::format_http_status_error(
            "GET",
            url,
            reply.status,
            &reply.body,
        ));
    }
    serde_json::from_str(&reply.body).map_err(|err| format!("decode {url}: {err}"))
}

pub(crate) async fn fetch_json_optional_404(
    url: &str,
) -> Result<Option<serde_json::Value>, String> {
    let reply = send_web_request("GET", url, None, None).await?;
    if reply.status == 404 {
        return Ok(None);
    }
    if !is_success(reply.status) {
        return Err(crate::core::format_http_status_error(
            "GET",
            url,
            reply.status,
            &reply.body,
        ));
    }
    serde_json::from_str(&reply.body)
        .map(Some)
        .map_err(|err| format!("decode {url}: {err}"))
}

pub(crate) async fn fetch_text_conditional(
    url: &str,
) -> Result<crate::core::FetchOutcome<String>, crate::client::wire::ConditionalGetError> {
    let cached = crate::client::base::cached_etag_for(url);
    let reply = send_web_request("GET", url, cached.as_deref(), None)
        .await
        .map_err(crate::client::wire::ConditionalGetError::Other)?;
    if let Some(tag) = &reply.etag {
        crate::client::base::store_etag_for(url, tag);
    }
    if reply.status == 304 {
        return Ok(crate::core::FetchOutcome::NotModified);
    }
    if reply.status == 404 {
        return Err(crate::client::wire::ConditionalGetError::NotFound);
    }
    if !is_success(reply.status) {
        return Err(crate::client::wire::ConditionalGetError::Other(
            crate::core::format_http_status_error("GET", url, reply.status, &reply.body),
        ));
    }
    Ok(crate::core::FetchOutcome::Modified(reply.body))
}

pub(crate) async fn fetch_json_with_etag(
    url: &str,
    etag: Option<&str>,
) -> Result<crate::client::wire::EtagJsonResponse, crate::client::wire::ConditionalGetError> {
    let reply = send_web_request("GET", url, etag, None)
        .await
        .map_err(crate::client::wire::ConditionalGetError::Other)?;
    if reply.status == 304 {
        return Ok(crate::client::wire::EtagJsonResponse {
            outcome: crate::core::FetchOutcome::NotModified,
            new_etag: reply.etag,
        });
    }
    if reply.status == 404 {
        return Err(crate::client::wire::ConditionalGetError::NotFound);
    }
    if !is_success(reply.status) {
        return Err(crate::client::wire::ConditionalGetError::Other(
            crate::core::format_http_status_error("GET", url, reply.status, &reply.body),
        ));
    }
    let val = serde_json::from_str(&reply.body)
        .map_err(|err| crate::client::wire::ConditionalGetError::Other(format!("decode {url}: {err}")))?;
    Ok(crate::client::wire::EtagJsonResponse {
        outcome: crate::core::FetchOutcome::Modified(val),
        new_etag: reply.etag,
    })
}

pub(crate) async fn fetch_watch_text(
    url: &str,
) -> Result<crate::client::wire::WatchHttpResponse, String> {
    let reply = send_web_request("GET", url, None, None).await?;
    if matches!(reply.status, 400 | 410) {
        return Ok(crate::client::wire::WatchHttpResponse::ResyncBody(
            reply.body,
        ));
    }
    if !is_success(reply.status) {
        return Err(crate::core::format_http_status_error(
            "GET",
            url,
            reply.status,
            &reply.body,
        ));
    }
    Ok(crate::client::wire::WatchHttpResponse::Body(reply.body))
}

pub(crate) async fn post_json_value(
    url: &str,
    body_json: &str,
) -> Result<serde_json::Value, crate::client::base::MutationError> {
    let reply = send_web_request("POST", url, None, Some(body_json))
        .await
        .map_err(crate::client::base::MutationError::Message)?;
    if !is_success(reply.status) {
        return Err(map_post_error(url, reply.status, &reply.body));
    }
    serde_json::from_str(&reply.body).map_err(|err| {
        crate::client::base::MutationError::Message(format!("decode {url}: {err}"))
    })
}

pub(crate) async fn post_json(
    url: &str,
    body_json: &str,
) -> Result<(), crate::client::base::MutationError> {
    let reply = send_web_request("POST", url, None, Some(body_json))
        .await
        .map_err(crate::client::base::MutationError::Message)?;
    if !is_success(reply.status) {
        return Err(map_post_error(url, reply.status, &reply.body));
    }
    Ok(())
}

pub(crate) async fn post_json_value_allow_400_404(
    url: &str,
    body_json: &str,
) -> crate::client::wire::PostJsonFallbackOutcome {
    let reply = match send_web_request("POST", url, None, Some(body_json)).await {
        Ok(r) => r,
        Err(err) => return crate::client::wire::PostJsonFallbackOutcome::Err(err),
    };
    if matches!(reply.status, 400 | 404) {
        return crate::client::wire::PostJsonFallbackOutcome::Unsupported;
    }
    if !is_success(reply.status) {
        return crate::client::wire::PostJsonFallbackOutcome::Err(
            crate::core::format_http_status_error("POST", url, reply.status, &reply.body),
        );
    }
    match serde_json::from_str::<serde_json::Value>(&reply.body) {
        Ok(val) => crate::client::wire::PostJsonFallbackOutcome::Ok(val),
        Err(err) => crate::client::wire::PostJsonFallbackOutcome::Err(format!("decode {url}: {err}")),
    }
}
