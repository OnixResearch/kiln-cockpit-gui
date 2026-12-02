//! Platform-neutral async HTTP JSON/text GET and POST transport facade.

pub(crate) enum ConditionalGetError {
    NotFound,
    Other(String),
}

pub(crate) enum PostJsonFallbackOutcome {
    Ok(serde_json::Value),
    Unsupported,
    Err(String),
}

pub(crate) struct EtagJsonResponse {
    pub(crate) outcome: crate::core::FetchOutcome<serde_json::Value>,
    pub(crate) new_etag: Option<String>,
}

pub(crate) enum WatchHttpResponse {
    Body(String),
    ResyncBody(String),
}

pub(crate) async fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::client::webwire::fetch_json(url).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::fetch_json(url).await
    }
}

pub(crate) async fn fetch_json_optional_404(
    url: &str,
) -> Result<Option<serde_json::Value>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::client::webwire::fetch_json_optional_404(url).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::fetch_json_optional_404(url).await
    }
}

pub(crate) async fn fetch_text_conditional(
    url: &str,
) -> Result<crate::core::FetchOutcome<String>, ConditionalGetError> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::client::webwire::fetch_text_conditional(url).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::fetch_text_conditional(url).await
    }
}

pub(crate) async fn fetch_json_with_etag(
    url: &str,
    etag: Option<&str>,
) -> Result<EtagJsonResponse, ConditionalGetError> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::client::webwire::fetch_json_with_etag(url, etag).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::fetch_json_with_etag(url, etag).await
    }
}

pub(crate) async fn fetch_json_conditional(
    url: &str,
) -> Result<crate::core::FetchOutcome<serde_json::Value>, ConditionalGetError> {
    let cached = crate::client::base::cached_etag_for(url);
    let reply = fetch_json_with_etag(url, cached.as_deref()).await?;
    if let Some(tag) = &reply.new_etag {
        crate::client::base::store_etag_for(url, tag);
    }
    Ok(reply.outcome)
}

pub(crate) async fn fetch_watch_text(url: &str) -> Result<WatchHttpResponse, String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::client::webwire::fetch_watch_text(url).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::fetch_watch_text(url).await
    }
}

pub(crate) async fn post_json_value<T: serde::Serialize>(
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<serde_json::Value, crate::client::base::MutationError> {
    let body_json = serde_json::to_string(payload).map_err(|err| {
        crate::client::base::MutationError::Message(format!("encode {url}: {err}"))
    })?;
    #[cfg(target_arch = "wasm32")]
    {
        let _unused = base_url;
        crate::client::webwire::post_json_value(url, &body_json).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::post_json_value(base_url, url, body_json).await
    }
}

pub(crate) async fn post_json<T: serde::Serialize>(
    base_url: &str,
    url: &str,
    payload: &T,
) -> Result<(), crate::client::base::MutationError> {
    let body_json = serde_json::to_string(payload).map_err(|err| {
        crate::client::base::MutationError::Message(format!("encode {url}: {err}"))
    })?;
    #[cfg(target_arch = "wasm32")]
    {
        let _unused = base_url;
        crate::client::webwire::post_json(url, &body_json).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::post_json(base_url, url, body_json).await
    }
}

pub(crate) async fn post_json_value_allow_400_404(
    base_url: &str,
    url: &str,
    payload: serde_json::Value,
) -> PostJsonFallbackOutcome {
    let body_json = match serde_json::to_string(&payload) {
        Ok(text) => text,
        Err(err) => return PostJsonFallbackOutcome::Err(format!("encode {url}: {err}")),
    };
    #[cfg(target_arch = "wasm32")]
    {
        let _unused = base_url;
        crate::client::webwire::post_json_value_allow_400_404(url, &body_json).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::post_json_value_allow_400_404(base_url, url, body_json).await
    }
}

pub(crate) async fn wait_next_sse_event(url: &str) -> Result<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _unused = url;
        Err("SSE probe unavailable in wasm; using /v1/watch polling".to_owned())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::client::nativewire::wait_next_sse_event(url).await
    }
}
