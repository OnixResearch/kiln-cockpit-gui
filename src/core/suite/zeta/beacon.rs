//! Bulk windows parsing, ETag cache / FetchOutcome, and coordinator stream decoding tests.

fn sample_bulk_windows_payload() -> serde_json::Value {
    serde_json::json!({
        "rv": 42,
        "cached_at_ms": 1_700_000_000_000u64,
        "hosts": [
            {
                "machine": "aspen3",
                "cached_at_ms": 1_700_000_000_000u64,
                "stale": false,
                "windows": [
                    {
                        "pane_id": "t2p",
                        "workspace_id": "ws-1",
                        "tab_id": "tab-1",
                        "agent_status": "working",
                        "agent": "claude",
                        "name": "worker-1",
                        "terminal_title": "SECRET",
                        "terminal_title_stripped": "safe-title",
                        "focused": true,
                        "terminal_id": "term-9"
                    }
                ]
            },
            {
                "machine": "britton-desktop",
                "cached_at_ms": 1_700_000_000_000u64,
                "stale": false,
                "windows": [
                    {
                        "pane_id": "w1:p1",
                        "workspace_id": "w1",
                        "tab_id": "t1",
                        "agent_status": "done"
                    }
                ]
            }
        ]
    })
}

#[test]
fn parses_multi_host_bulk_windows_and_rejects_malformed() {
    let payload = sample_bulk_windows_payload();
    let (panes, meta) =
        crate::core::parse_bulk_windows_json(&payload).unwrap_or_else(|| unreachable!());
    assert_eq!(panes.len(), 2);
    assert_eq!(meta.len(), 2);
    let aspen = meta
        .get(&crate::core::pane_meta_key("aspen3", "t2p"))
        .unwrap_or_else(|| unreachable!());
    assert_eq!(aspen.terminal_title, None);
    assert_eq!(aspen.terminal_title_stripped.as_deref(), Some("safe-title"));
    assert_eq!(aspen.terminal_id.as_deref(), Some("term-9"));
    assert!(aspen.focused);

    let desktop = meta
        .get(&crate::core::pane_meta_key("britton-desktop", "w1:p1"))
        .unwrap_or_else(|| unreachable!());
    assert!(!desktop.seen);

    assert!(crate::core::parse_bulk_windows_json(&serde_json::json!({"windows": []})).is_none());
}

#[test]
fn handles_etag_cache_eviction_sanitization_and_fetch_outcome() {
    let mut cache = crate::core::EtagCache::new();
    assert!(cache.is_empty());
    cache.record("http://127.0.0.1:8095/v1/snapshot", "\"rv-10\"");
    assert_eq!(
        cache.get("http://127.0.0.1:8095/v1/snapshot"),
        Some("\"rv-10\"")
    );

    cache.record("http://127.0.0.1:8095/v1/work", "  ");
    cache.record("http://127.0.0.1:8095/v1/work", "\"bad\r\nheader\"");
    assert_eq!(cache.get("http://127.0.0.1:8095/v1/work"), None);

    for idx in 0..(crate::core::MAX_ETAG_CACHE_ENTRIES + 10) {
        cache.record(format!("http://host/ep/{idx:04}"), &format!("\"rv-{idx}\""));
    }
    assert_eq!(cache.len(), crate::core::MAX_ETAG_CACHE_ENTRIES);

    cache.invalidate("http://host/ep/0130");
    assert_eq!(cache.get("http://host/ep/0130"), None);
    cache.clear();
    assert!(cache.is_empty());

    let modified = crate::core::FetchOutcome::Modified(41u64).map(|n| n + 1);
    assert!(modified.is_modified());
    assert_eq!(modified.into_modified(), Some(42));
    let not_mod: crate::core::FetchOutcome<u64> = crate::core::FetchOutcome::NotModified;
    assert!(!not_mod.is_modified());
    assert_eq!(not_mod.map(|n| n + 1).into_modified(), None);
}

#[test]
fn decodes_coordinator_stream_base64_and_sse_chunks() {
    assert_eq!(
        crate::core::decode_base64_standard("").ok(),
        Some(Vec::new())
    );
    assert_eq!(
        crate::core::decode_base64_standard("Zg==").ok(),
        Some(b"f".to_vec())
    );
    assert_eq!(
        crate::core::decode_base64_standard("Zm8=").ok(),
        Some(b"fo".to_vec())
    );
    assert_eq!(
        crate::core::decode_base64_standard("aGVsbG8gd29ybGQK").ok(),
        Some(b"hello world\n".to_vec())
    );
    assert!(crate::core::decode_base64_standard("!!!").is_err());
    assert!(crate::core::decode_base64_standard("abc").is_err());
    assert!(crate::core::decode_base64_standard("Zm=o").is_err());

    let chunk = crate::core::parse_coordinator_stream_event(
        "chunk",
        r#"{"seq":7,"data_b64":"G1szMm1PSxtbMG0="}"#,
    )
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        chunk,
        crate::core::CoordinatorStreamEvent::Chunk {
            seq: 7,
            bytes: b"\x1b[32mOK\x1b[0m".to_vec(),
        }
    );

    let fallback = crate::core::parse_coordinator_stream_event(
        "fallback",
        r#"{"reason":"hc unavailable on coordinator"}"#,
    )
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        fallback,
        crate::core::CoordinatorStreamEvent::Fallback {
            reason: "hc unavailable on coordinator".to_owned(),
        }
    );

    assert_eq!(
        crate::core::parse_coordinator_stream_event("keepalive", "").ok(),
        Some(crate::core::CoordinatorStreamEvent::Keepalive)
    );
    assert!(crate::core::parse_coordinator_stream_event("chunk", "{not-json").is_err());
    assert_eq!(
        crate::core::build_pane_stream_subpath("aspen3", "t2p", 500, true).ok(),
        Some("/machines/aspen3/windows/t2p/stream?history=500&observe=true".to_owned())
    );
    assert!(crate::core::build_pane_stream_subpath("Bad_Host", "t2p", 500, true).is_err());
}
