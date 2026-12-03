//! HTTP client regression tests covering URL normalization, conflict parsing, watch, and offline handling.

const SAMPLE_HEX_ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn verify_trailing_slash_renew(auth: &crate::core::CallerAuthContext<'_>) -> Result<(), String> {
    let (base, handle) = crate::client::suite::spawn_one_shot_http(
        "200 OK",
        "",
        r#"{"outcome":"renewed","claim":{"fence":43}}"#,
    )?;
    let trailing_base = format!("{base}/");
    let renew_witness = crate::core::prove_claim_renew(
        auth,
        &kiln_fleet_core::action_witnesses::ClaimRenewInput {
            identity: SAMPLE_HEX_ID,
            fence: 42,
            is_open: true,
            expires_ms: Some(20_000),
            now_ms: 10_000,
            holder_host: None,
        },
    )
    .map_err(|b| b.reason())?;
    let outcome = iced::futures::executor::block_on(crate::client::execute_mutation_for_connection(
        &trailing_base,
        &crate::core::PendingMutation::RenewClaim {
            witness: renew_witness,
            scope: "aspen3 .".to_owned(),
        },
        crate::core::HC_ALL_CONNECTION_ID,
    ));
    let req_raw = handle.join().unwrap_or_default();
    assert!(
        req_raw.starts_with(&format!("POST /v1/claims/{SAMPLE_HEX_ID}/renew HTTP/1.1")),
        "unexpected request line: {req_raw}"
    );
    assert!(
        req_raw
            .to_ascii_lowercase()
            .contains(&format!("origin: {}", base.to_ascii_lowercase())),
        "missing normalized Origin header: {req_raw}"
    );
    assert!(
        req_raw.contains(r#""lease_minutes":30"#),
        "whole-machine scope must send 30m cap: {req_raw}"
    );
    assert!(outcome.is_ok(), "expected ok renewal, got {outcome:?}");
    if let Ok(ok) = outcome {
        assert!(ok.message.contains("42 -> 43"), "got {}", ok.message);
    }
    Ok(())
}

fn verify_stale_fence_rejected(auth: &crate::core::CallerAuthContext<'_>) -> Result<(), String> {
    let (base2, handle2) = crate::client::suite::spawn_one_shot_http(
        "200 OK",
        "",
        r#"{"outcome":{"stale_fence":{"expected":42,"current":44}}}"#,
    )?;
    let renew_witness2 = crate::core::prove_claim_renew(
        auth,
        &kiln_fleet_core::action_witnesses::ClaimRenewInput {
            identity: SAMPLE_HEX_ID,
            fence: 42,
            is_open: true,
            expires_ms: Some(20_000),
            now_ms: 10_000,
            holder_host: None,
        },
    )
    .map_err(|b| b.reason())?;
    let err = iced::futures::executor::block_on(crate::client::execute_mutation_for_connection(
        &base2,
        &crate::core::PendingMutation::RenewClaim {
            witness: renew_witness2,
            scope: "onixresearch/kiln .".to_owned(),
        },
        crate::core::HC_ALL_CONNECTION_ID,
    ));
    assert!(handle2.join().is_ok());
    assert!(err.is_err());
    if let Err(e) = err {
        assert!(e.into_message().contains("stale_fence"));
    }
    Ok(())
}

fn verify_http_400_clean_error(auth: &crate::core::CallerAuthContext<'_>) -> Result<(), String> {
    let (base3, handle3) = crate::client::suite::spawn_one_shot_http(
        "400 Bad Request",
        "",
        r#"{"error":"pause reason is required","code":"fleet_body"}"#,
    )?;
    let pause_witness =
        crate::core::prove_machine_pause(auth, "aspen3", &[], &std::collections::BTreeSet::new())
            .map_err(|b| b.reason())?;
    let err_400 = iced::futures::executor::block_on(crate::client::pause_machine(
        &base3,
        &pause_witness,
        "maintenance",
    ));
    assert!(handle3.join().is_ok());
    assert!(err_400.is_err());
    if let Err(e) = err_400 {
        let msg = e.into_message();
        assert!(
            msg.contains("pause reason is required [fleet_body]"),
            "got {msg}"
        );
        assert!(!msg.contains(r#"{"error":"#), "raw JSON leaked: {msg}");
    }
    Ok(())
}

fn verify_http_409_conflict(auth: &crate::core::CallerAuthContext<'_>) -> Result<(), String> {
    let (base4, handle4) = crate::client::suite::spawn_one_shot_http(
        "409 Conflict",
        "",
        r#"{"code":"fleet_cas_conflict","error":"stale resource version","current_rv":99}"#,
    )?;
    let reprio_witness =
        crate::core::prove_work_reprioritize(auth, SAMPLE_HEX_ID, "onixresearch/kiln", 50, 80)
            .map_err(|b| b.reason())?;
    let err_409 = iced::futures::executor::block_on(crate::client::execute_mutation_for_connection(
        &base4,
        &crate::core::PendingMutation::ReprioritizeWork {
            witness: reprio_witness,
            title: "fix".to_owned(),
            expected_rv: Some(90),
        },
        crate::core::HC_ALL_CONNECTION_ID,
    ));
    assert!(handle4.join().is_ok());
    assert!(matches!(
        err_409,
        Err(crate::client::MutationError::Conflict(_))
    ));
    Ok(())
}

#[test]
fn pass2_trailing_slash_normalization_origin_header_and_error_extraction() -> Result<(), String> {
    let auth = crate::core::CallerAuthContext::peer_operator("britton@desktop", "desktop");
    verify_trailing_slash_renew(&auth)?;
    verify_stale_fence_rejected(&auth)?;
    verify_http_400_clean_error(&auth)?;
    verify_http_409_conflict(&auth)?;
    Ok(())
}

#[test]
fn pass5_watch_410_400_304_etag_and_offline_recovery() -> Result<(), String> {
    let (base1, h1) = crate::client::suite::spawn_one_shot_http(
        "410 Gone",
        "",
        r#"{"code":"resync_required","current_head_rv":500}"#,
    )?;
    let batch_410 = iced::futures::executor::block_on(crate::client::poll_watch(&base1, 10))?;
    assert!(h1.join().is_ok());
    assert!(batch_410.resync_required);
    assert_eq!(batch_410.head_rv, 500);

    let (base2, h2) = crate::client::suite::spawn_one_shot_http(
        "400 Bad Request",
        "",
        r#"{"error":"cursor rv 9999 exceeds current head rv 12","code":"fleet_watch_cursor_ahead"}"#,
    )?;
    let batch_400 = iced::futures::executor::block_on(crate::client::poll_watch(&base2, 9999))?;
    assert!(h2.join().is_ok());
    assert!(batch_400.resync_required);

    let (base3, h3) =
        crate::client::suite::spawn_one_shot_http("304 Not Modified", "ETag: \"hc-rv-1\"\r\n", "")?;
    let mut cache = crate::core::EtagCache::new();
    cache.record(format!("{base3}/v1/hc/connections"), "\"hc-rv-1\"");
    let res_304 =
        iced::futures::executor::block_on(crate::client::fetch_hc_connections(&base3, &mut cache))?;
    let req3 = h3.join().unwrap_or_default();
    assert!(
        req3.to_ascii_lowercase()
            .contains("if-none-match: \"hc-rv-1\"")
    );
    assert!(!res_304.is_modified());

    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind: {e}"))?;
    let closed_addr = listener.local_addr().map_err(|e| format!("addr: {e}"))?;
    drop(listener);
    let offline = iced::futures::executor::block_on(crate::client::fetch_snapshot(&format!(
        "http://{closed_addr}"
    )));
    assert_eq!(offline.dispatch_state, "unreachable");
    assert!(offline.error.is_some());
    assert_eq!(offline.observed_at_ms, 0);
    Ok(())
}
