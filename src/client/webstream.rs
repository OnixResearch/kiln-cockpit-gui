//! Streaming `/v1/watch` reads (browser `fetch` + `ReadableStream` on wasm32) and pane
//! WebSocket URL derivation.

#[cfg(target_arch = "wasm32")]
const MAX_STREAM_BYTES: usize = 256 * 1_024;
#[cfg(target_arch = "wasm32")]
const MAX_STREAM_CHUNKS: usize = 4_096;

/// Whether more bytes may still arrive on a streaming response body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamPhase {
    Open,
    Ended,
}

/// First complete SSE `data:` payload in `buf`; for JSON watch bodies, the trimmed
/// document once it parses or the stream has ended. `None` means "read more".
#[must_use]
pub fn extract_stream_payload(buf: &str, phase: StreamPhase) -> Option<String> {
    let is_ended = phase == StreamPhase::Ended;
    let body = buf.trim();
    if body.starts_with('{') || body.starts_with('[') {
        let is_complete = is_ended || serde_json::from_str::<serde_json::Value>(body).is_ok();
        return is_complete.then(|| body.to_owned());
    }
    let settled = if is_ended {
        buf
    } else {
        buf.rsplit_once('\n').map_or("", |(head, _)| head)
    };
    settled.lines().find_map(|line| {
        line.strip_prefix("data:")
            .map(str::trim)
            .filter(|data| !data.is_empty())
            .map(ToOwned::to_owned)
    })
}

/// Extracts the first complete blank-line-delimited cockpit SSE frame (`event:` + `data:`)
/// from `buf`, skipping comment/keepalive-only frames. Returns `None` while waiting for
/// the trailing blank line when `phase == StreamPhase::Open`.
#[must_use]
pub fn extract_cockpit_sse_frame_bytes(buf: &[u8], phase: StreamPhase) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(buf).ok()?;
    let mut current = String::new();
    let mut has_event = false;
    let mut has_data = false;

    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() {
            if has_event && has_data {
                current.push_str("\n\n");
                return Some(current.into_bytes());
            }
            current.clear();
            has_event = false;
            has_data = false;
            continue;
        }
        if line.starts_with(':') {
            continue;
        }
        if line.starts_with("event:") {
            has_event = true;
        } else if line.starts_with("data:") {
            has_data = true;
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(line);
    }

    if phase == StreamPhase::Ended && has_event && has_data {
        current.push_str("\n\n");
        return Some(current.into_bytes());
    }
    None
}

/// Derive the `ws://` / `wss://` form of the pane stream endpoint for
/// upgrade-capable proxies. `None` for non-HTTP bases or invalid pane addresses.
#[must_use]
pub fn build_pane_ws_url(base_url: &str, machine: &str, pane_id: &str) -> Option<String> {
    let http = crate::client::build_pane_stream_url(base_url, machine, pane_id, true, "")?;
    if let Some(rest) = http.strip_prefix("https://") {
        return Some(format!("wss://{rest}"));
    }
    http.strip_prefix("http://")
        .map(|rest| format!("ws://{rest}"))
}

#[cfg(target_arch = "wasm32")]
fn js_error(val: &wasm_bindgen::JsValue) -> String {
    val.as_string()
        .or_else(|| {
            js_sys::Reflect::get(val, &wasm_bindgen::JsValue::from_str("message"))
                .ok()
                .and_then(|v| v.as_string())
        })
        .unwrap_or_else(|| format!("{val:?}"))
}

#[cfg(target_arch = "wasm32")]
async fn open_watch_reader(url: &str) -> Result<web_sys::ReadableStreamDefaultReader, String> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or_else(|| "browser window unavailable".to_owned())?;
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let headers = web_sys::Headers::new().map_err(|e| js_error(&e))?;
    headers
        .set("Accept", "text/event-stream, application/json")
        .map_err(|e| js_error(&e))?;
    if let Some(auth) = crate::client::auth_header_value() {
        headers
            .set("Authorization", &auth)
            .map_err(|e| js_error(&e))?;
    }
    init.set_headers(headers.as_ref());
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| js_error(&e))?;
    let resp: web_sys::Response =
        wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&req))
            .await
            .map_err(|e| crate::core::format_transport_error_message("GET", url, &js_error(&e)))?
            .dyn_into()
            .map_err(|_| format!("GET {url}: unexpected fetch response object"))?;
    if !resp.ok() {
        return Err(format!("GET {url}: HTTP {}", resp.status()));
    }
    let body = resp
        .body()
        .ok_or_else(|| "streaming fetch bodies are unsupported in this browser".to_owned())?;
    body.get_reader()
        .dyn_into()
        .map_err(|_| "ReadableStream default reader is unsupported in this browser".to_owned())
}

/// Read the first SSE `data:` frame (or JSON watch chunk) from `GET {prefix}/watch?since=<rv>`
/// through a streaming `fetch` body, cancelling the stream once a frame arrives.
#[cfg(target_arch = "wasm32")]
pub async fn stream_watch_sse_line(base_url: &str, since_rv: u64) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    let url = crate::client::base::endpoint_url(base_url, &format!("/watch?since={since_rv}"));
    let reader = open_watch_reader(&url).await?;
    let mut bytes: Vec<u8> = Vec::new();
    let mut outcome = Err(format!("GET {url}: stream ended without a watch frame"));
    for _ in 0..MAX_STREAM_CHUNKS {
        let chunk = wasm_bindgen_futures::JsFuture::from(reader.read())
            .await
            .map_err(|e| js_error(&e))?;
        let field =
            |name: &str| js_sys::Reflect::get(&chunk, &wasm_bindgen::JsValue::from_str(name));
        let is_done = field("done").ok().and_then(|v| v.as_bool()).unwrap_or(true);
        let phase = if is_done {
            StreamPhase::Ended
        } else {
            StreamPhase::Open
        };
        if let Ok(value) = field("value")
            && let Some(array) = value.dyn_ref::<js_sys::Uint8Array>()
        {
            bytes.extend(array.to_vec());
        }
        if let Some(payload) = extract_stream_payload(&String::from_utf8_lossy(&bytes), phase) {
            outcome = Ok(payload);
            break;
        }
        if is_done || bytes.len() > MAX_STREAM_BYTES {
            break;
        }
    }
    let _cancel = reader.cancel();
    outcome
}

/// Native builds poll `/v1/watch`; streaming `fetch` reads exist only in the browser.
#[cfg(not(target_arch = "wasm32"))]
pub async fn stream_watch_sse_line(base_url: &str, since_rv: u64) -> Result<String, String> {
    let _unused = (base_url, since_rv);
    Err("streaming watch reads are browser-only; native uses /v1/watch polling".to_owned())
}

/// Reads the next complete typed SSE frame (`mantle_status`, `fleet_pulse`, `fleet_summary`,
/// or `heartbeat`) from `GET {base_url}/api/cockpit/events` via browser `fetch` +
/// `ReadableStreamDefaultReader`.
#[cfg(target_arch = "wasm32")]
pub async fn stream_cockpit_events_chunk(base_url: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen::JsCast;
    let base = crate::core::normalize_base_url(base_url);
    let url = format!("{base}{}", crate::sse::COCKPIT_EVENTS_ROUTE);
    let reader = open_watch_reader(&url).await?;
    let mut bytes: Vec<u8> = Vec::new();
    let mut outcome = Err(format!("GET {url}: stream ended without a cockpit SSE frame"));
    for _ in 0..MAX_STREAM_CHUNKS {
        let chunk = wasm_bindgen_futures::JsFuture::from(reader.read())
            .await
            .map_err(|e| js_error(&e))?;
        let field =
            |name: &str| js_sys::Reflect::get(&chunk, &wasm_bindgen::JsValue::from_str(name));
        let is_done = field("done").ok().and_then(|v| v.as_bool()).unwrap_or(true);
        let phase = if is_done {
            StreamPhase::Ended
        } else {
            StreamPhase::Open
        };
        if let Ok(value) = field("value")
            && let Some(array) = value.dyn_ref::<js_sys::Uint8Array>()
        {
            bytes.extend(array.to_vec());
        }
        if let Some(frame) = extract_cockpit_sse_frame_bytes(&bytes, phase) {
            outcome = Ok(frame);
            break;
        }
        if is_done || bytes.len() > MAX_STREAM_BYTES {
            break;
        }
    }
    let _cancel = reader.cancel();
    outcome
}

/// Native builds use `wait_next_sse_event` (`ureq`); `ReadableStream` SSE reads are browser-only.
#[cfg(not(target_arch = "wasm32"))]
pub async fn stream_cockpit_events_chunk(base_url: &str) -> Result<Vec<u8>, String> {
    let _unused = base_url;
    Err("streaming cockpit SSE fetch reads are browser-only; native uses ureq SSE".to_owned())
}
