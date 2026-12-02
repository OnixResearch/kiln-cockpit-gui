//! Watch poll batch parsing, finalizer row parsing, and claim delta application.

/// Parse a `GET /v1/watch?since=<rv>` JSON response, preserving `Bookmark` `rv`
/// cursors, incremental `payload_json` delta frames, and `410` `resync_required`.
#[must_use]
pub fn parse_watch_poll_batch(raw: &str) -> Option<crate::core::WatchPollBatch> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    if matches!(
        value.get("code").and_then(serde_json::Value::as_str),
        Some("resync_required" | "fleet_watch_cursor_ahead")
    ) {
        let head_rv = value
            .get("current_head_rv")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        return Some(crate::core::WatchPollBatch {
            head_rv,
            bookmark_rv: 0,
            events: Vec::new(),
            resync_required: true,
        });
    }
    let head_rv = value.get("head_rv").and_then(serde_json::Value::as_u64)?;
    let mut bookmark_rv = value
        .pointer("/bookmark/rv")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(head_rv);
    let mut events = Vec::new();
    if let Some(raw_events) = value.get("events") {
        let arr = raw_events.as_array()?;
        if arr.len() > crate::core::MAX_WATCH_EVENTS_PER_BATCH {
            return None;
        }
        events.reserve(arr.len());
        for item in arr {
            let rv = item.get("rv").and_then(serde_json::Value::as_u64)?;
            let kind = item
                .get("kind")
                .and_then(serde_json::Value::as_str)?
                .to_owned();
            let resource = item
                .get("resource")
                .and_then(serde_json::Value::as_str)?
                .to_owned();
            let key = item
                .get("key")
                .and_then(serde_json::Value::as_str)?
                .to_owned();
            let payload_json = match item.get("payload_json") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(s)) => Some(s.clone()),
                Some(_) => return None,
            };
            if kind == "bookmark" || resource == "bookmark" {
                bookmark_rv = bookmark_rv.max(rv);
            }
            events.push(crate::core::WatchEventFrame {
                rv,
                kind,
                resource,
                key,
                payload_json,
            });
        }
    }
    Some(crate::core::WatchPollBatch {
        head_rv,
        bookmark_rv,
        events,
        resync_required: false,
    })
}

pub(super) fn parse_finalizer_row_from_value(
    attempt: &str,
    value: &serde_json::Value,
) -> Option<(crate::core::FinalizerRow, Vec<String>)> {
    let phase_obj = value.get("phase")?;
    let phase = phase_obj
        .get("phase")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown")
        .to_owned();
    let pending_keys: Vec<String> = value
        .get("pending")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| crate::core::is_valid_finalizer_key(s))
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let pending_count = value
        .get("pending")
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    let stuck_key = phase_obj
        .get("stuck_key")
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned);
    let last_error = phase_obj
        .get("last_error")
        .and_then(serde_json::Value::as_str)
        .map(ToOwned::to_owned);
    Some((
        crate::core::FinalizerRow {
            attempt: attempt.to_owned(),
            phase,
            pending_count,
            stuck_key,
            last_error,
        },
        pending_keys,
    ))
}

pub(super) fn apply_claim_delta(
    snapshot: &mut crate::core::CockpitSnapshot,
    ev: &crate::core::WatchEventFrame,
) -> Result<(), String> {
    match ev.kind.as_str() {
        "deleted" => {
            snapshot.claims.retain(|c| c.identity != ev.key);
            snapshot.claim_meta.remove(&ev.key);
            Ok(())
        }
        "added" | "modified" => {
            let raw = ev
                .payload_json
                .as_deref()
                .ok_or_else(|| "claim delta missing payload_json".to_owned())?;
            let val: serde_json::Value = serde_json::from_str(raw)
                .map_err(|_| "claim delta invalid payload_json".to_owned())?;
            if let Some(state_val) = val.get("state")
                && state_val.as_str() != Some("open")
            {
                let id = val
                    .get("identity")
                    .and_then(serde_json::Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&ev.key);
                snapshot.claims.retain(|c| c.identity != id);
                snapshot.claim_meta.remove(id);
                return Ok(());
            }
            let row = crate::core::schema::parse_claim_row_from_value(&val, &ev.key)
                .ok_or_else(|| "claim delta malformed".to_owned())?;
            if let Some(meta) = crate::core::schema::parse_claim_item_meta_from_value(&val) {
                snapshot.claim_meta.insert(row.identity.clone(), meta);
            }
            if let Some(existing) = snapshot
                .claims
                .iter_mut()
                .find(|c| c.identity == row.identity)
            {
                *existing = row;
            } else {
                snapshot.claims.push(row);
            }
            Ok(())
        }
        other => Err(format!("unsupported claim watch kind '{other}'")),
    }
}
