//! Claim TTL urgency badge classification and claim/session renewal parsing tests.

#[test]
fn classifies_claim_ttl_urgency_badges() {
    let now = 5_000_000;
    let healthy = crate::core::classify_claim_ttl_badge(now + 42 * 60_000, now);
    assert_eq!(
        healthy.urgency,
        kiln_fleet_core::renewal::LeaseUrgency::Healthy
    );
    assert_eq!(healthy.label, "42m");
    assert_eq!(healthy.tone, crate::core::SignalTone::Success);

    let soon = crate::core::classify_claim_ttl_badge(now + 8 * 60_000, now);
    assert_eq!(
        soon.urgency,
        kiln_fleet_core::renewal::LeaseUrgency::ExpiringSoon
    );
    assert_eq!(soon.label, "8m!");
    assert_eq!(soon.tone, crate::core::SignalTone::Warning);

    let critical = crate::core::classify_claim_ttl_badge(now + 60_000, now);
    assert_eq!(
        critical.urgency,
        kiln_fleet_core::renewal::LeaseUrgency::Critical
    );
    assert_eq!(critical.label, "1m!!");
    assert_eq!(critical.tone, crate::core::SignalTone::Danger);

    let critical_secs = crate::core::classify_claim_ttl_badge(now + 45_000, now);
    assert_eq!(
        critical_secs.urgency,
        kiln_fleet_core::renewal::LeaseUrgency::Critical
    );
    assert_eq!(critical_secs.label, "45s!!");
    assert_eq!(critical_secs.tone, crate::core::SignalTone::Danger);

    let expired = crate::core::classify_claim_ttl_badge(now, now);
    assert_eq!(
        expired.urgency,
        kiln_fleet_core::renewal::LeaseUrgency::Expired
    );
    assert_eq!(expired.label, "EXPIRED");
    assert_eq!(expired.tone, crate::core::SignalTone::Danger);
}

#[test]
fn parses_claim_metadata_and_collects_active_sessions() {
    let now = 5_000_000;
    let claims_val = serde_json::json!({
        "claims": [
            {
                "identity": "clm-1",
                "expires_ms": now + 42 * 60_000,
                "holder": { "tool": "codex", "host": "aspen3", "session": "sess-42" }
            },
            {
                "identity": "clm-2",
                "expires_ms": now + 8 * 60_000,
                "holder": { "tool": "codex", "host": "aspen3", "session": "sess-42" }
            }
        ]
    });
    let meta = crate::core::parse_claim_meta_json(&claims_val);
    assert_eq!(
        meta.get("clm-1").and_then(|m| m.expires_ms),
        Some(now + 42 * 60_000)
    );
    assert_eq!(
        meta.get("clm-1").and_then(|m| m.session.as_deref()),
        Some("sess-42")
    );
    let rows = vec![
        crate::core::ClaimRow {
            identity: "clm-1".to_owned(),
            scope: "onixresearch/kiln crates/a".to_owned(),
            holder: "codex@aspen3".to_owned(),
            fence: 10,
            purpose: "edit".to_owned(),
            expires_ms: Some(now + 1_200_000),
            state: Some("open".to_owned()),
        },
        crate::core::ClaimRow {
            identity: "clm-2".to_owned(),
            scope: "onixresearch/kiln crates/b".to_owned(),
            holder: "codex@aspen3".to_owned(),
            fence: 11,
            purpose: "edit".to_owned(),
            expires_ms: Some(now + 1_200_000),
            state: Some("open".to_owned()),
        },
    ];
    assert_eq!(
        crate::core::active_claim_sessions(&rows, &meta),
        vec![("sess-42".to_owned(), 2)]
    );
}

#[test]
fn validates_renew_claim_and_session_requests_and_notices() {
    let now = 5_000_000;
    let renew_resp_val = serde_json::json!({
        "outcome": "renewed",
        "claim": { "identity": "clm-1", "fence": 11, "expires_ms": now + 3_600_000 },
        "next_renew_after_ms": 1_200_000
    });
    assert_eq!(
        crate::core::parse_renew_claim_bumped_fence(&renew_resp_val),
        Some(11)
    );
    assert_eq!(
        crate::core::format_renew_claim_notice(
            "onixresearch/kiln crates/a",
            10,
            Some(11),
            crate::core::CLAIM_RENEW_MINUTES
        ),
        "Renewed claim onixresearch/kiln crates/a (+60m, fence 10 -> 11)."
    );

    let req = crate::core::build_renew_session_request("sess-42", Some("codex"), Some(60))
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(req.session, "sess-42");
    assert_eq!(req.tool.as_deref(), Some("codex"));
    assert_eq!(req.lease_minutes, Some(60));
    assert!(crate::core::build_renew_session_request("   ", None, Some(60)).is_err());
    assert!(crate::core::build_renew_session_request("bad\nsess", None, Some(60)).is_err());
    assert!(crate::core::build_renew_session_request("sess-42", None, Some(0)).is_err());

    let id_hex = "a".repeat(64);
    let batch_json = serde_json::json!({
        "session": "sess-42",
        "renewed": [
            {
                "identity": id_hex,
                "scope": "onixresearch/kiln crates/a",
                "previous_fence": 10,
                "fence": 11,
                "expires_ms": now + 3_600_000,
                "next_renew_after_ms": 1_200_000
            }
        ],
        "skipped": []
    });
    let parsed = crate::core::parse_renew_session_response_json(&batch_json)
        .unwrap_or_else(|| unreachable!());
    assert_eq!(parsed.session, "sess-42");
    assert_eq!(parsed.renewed.len(), 1);
    assert_eq!(parsed.renewed.first().map(|c| c.fence), Some(11));
    assert_eq!(
        crate::core::format_renew_session_notice(&parsed),
        "Renewed session 'sess-42': onixresearch/kiln crates/a (fence 10 -> 11)."
    );
}
