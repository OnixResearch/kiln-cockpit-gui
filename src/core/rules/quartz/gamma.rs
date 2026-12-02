//! Pure RFC 4648 base64 decoder and brokered SSE coordinator stream frame parser.

fn decode_base64_value(byte: u8) -> Result<u8, String> {
    match byte {
        b'A'..=b'Z' => Ok(byte.saturating_sub(b'A')),
        b'a'..=b'z' => Ok(byte.saturating_sub(b'a').saturating_add(26)),
        b'0'..=b'9' => Ok(byte.saturating_sub(b'0').saturating_add(52)),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(format!("invalid base64 byte 0x{byte:02x}")),
    }
}

/// Pure standard RFC 4648 base64 decoder (`A-Z`, `a-z`, `0-9`, `+`, `/`, `=`) with
/// zero `unsafe` and zero slice indexing. Ignores ASCII whitespace.
pub fn decode_base64_standard(input: &str) -> Result<Vec<u8>, String> {
    if input.len() > super::alpha::MAX_STREAM_CHUNK_B64_BYTES {
        return Err(format!(
            "base64 payload exceeds {} bytes",
            super::alpha::MAX_STREAM_CHUNK_B64_BYTES
        ));
    }
    let mut out = Vec::with_capacity((input.len() / 4).saturating_mul(3));
    let mut quad = [0u8; 4];
    let mut qlen = 0usize;
    let mut pad_count = 0usize;
    let mut has_seen_pad = false;

    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        let val = if b == b'=' {
            has_seen_pad = true;
            pad_count = pad_count.saturating_add(1);
            if pad_count > 2 {
                return Err("invalid base64 padding".to_owned());
            }
            0u8
        } else {
            if has_seen_pad {
                return Err("non-padding base64 character after '='".to_owned());
            }
            decode_base64_value(b)?
        };
        if let Some(slot) = quad.get_mut(qlen) {
            *slot = val;
        }
        qlen = qlen.saturating_add(1);
        if qlen == 4 {
            let b0 = quad.first().copied().unwrap_or(0);
            let b1 = quad.get(1).copied().unwrap_or(0);
            let b2 = quad.get(2).copied().unwrap_or(0);
            let b3 = quad.get(3).copied().unwrap_or(0);
            out.push((b0 << 2) | (b1 >> 4));
            if pad_count < 2 {
                out.push((b1 << 4) | (b2 >> 2));
            }
            if pad_count == 0 {
                out.push((b2 << 6) | b3);
            }
            qlen = 0;
            pad_count = 0;
        }
    }

    if qlen != 0 {
        return Err("truncated base64 quantum".to_owned());
    }
    Ok(out)
}

/// Decoded SSE event from coordinator brokered PTY stream (`GET /v1/machines/{m}/windows/{p}/stream`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CoordinatorStreamEvent {
    Chunk { seq: u64, bytes: Vec<u8> },
    Fallback { reason: String },
    Keepalive,
}

/// Decode one SSE `(event_name, data)` frame emitted by `PaneStreamBroker`.
pub fn parse_coordinator_stream_event(
    event_name: &str,
    data: &str,
) -> Result<CoordinatorStreamEvent, String> {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return Ok(CoordinatorStreamEvent::Keepalive);
    }
    let event = event_name.trim();
    let val: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid SSE JSON: {err}"))?;
    if event.eq_ignore_ascii_case("fallback") {
        let reason = val
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .map(crate::core::schema::clean_inline_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "coordinator PTY stream unavailable".to_owned());
        return Ok(CoordinatorStreamEvent::Fallback { reason });
    }
    if event.eq_ignore_ascii_case("keepalive") || event.eq_ignore_ascii_case("ping") {
        return Ok(CoordinatorStreamEvent::Keepalive);
    }
    if let Some(b64) = val.get("data_b64").and_then(serde_json::Value::as_str) {
        let seq = val
            .get("seq")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let bytes = decode_base64_standard(b64)?;
        return Ok(CoordinatorStreamEvent::Chunk { seq, bytes });
    }
    if let Some(reason) = val.get("reason").and_then(serde_json::Value::as_str) {
        return Ok(CoordinatorStreamEvent::Fallback {
            reason: crate::core::schema::clean_inline_text(reason),
        });
    }
    Err(format!("unrecognized coordinator stream event '{event}'"))
}
