//! Decision answer transport plus streaming-watch payload extraction and pane WebSocket URLs.

const OPEN_DECISION: &str = "0a1b2c3d";

fn operator() -> crate::core::CallerAuthContext<'static> {
    crate::core::CallerAuthContext {
        connected: true,
        role: crate::core::TokenRole::Admin,
        is_peer_operator: true,
        principal: "alice",
        machine: "britton-desktop",
        allowed_repos: &[],
    }
}

#[test]
fn answer_decision_posts_text_to_decision_endpoint() -> Result<(), String> {
    let (base, handle) = crate::client::suite::spawn_one_shot_http(
        "200 OK",
        "",
        r#"{"decision":"0a1b2c3d","answered":true}"#,
    )?;
    let witness = crate::core::upgrade::prove_decision_answer(&operator(), OPEN_DECISION, "ship")?;
    let outcome =
        iced::futures::executor::block_on(crate::client::execute_mutation_for_connection(
            &base,
            &crate::core::PendingMutation::AnswerDecision { witness },
            crate::core::HC_ALL_CONNECTION_ID,
        ));
    let req_raw = handle.join().unwrap_or_default();
    let request_line = format!("POST /v1/decisions/{OPEN_DECISION}/answer HTTP/1.1");
    assert!(
        req_raw.starts_with(&request_line),
        "unexpected request line: {req_raw}"
    );
    assert!(
        req_raw.ends_with(r#"{"text":"ship"}"#),
        "unexpected body: {req_raw}"
    );
    let message = outcome
        .map_err(crate::client::MutationError::into_message)?
        .message;
    assert!(message.contains("Answered decision"));
    assert!(message.contains("alice"));
    Ok(())
}

#[test]
fn answer_decision_surfaces_server_refusal() -> Result<(), String> {
    let (base, handle) = crate::client::suite::spawn_one_shot_http(
        "404 Not Found",
        "",
        r#"{"error":"no such decision","code":"decision_missing"}"#,
    )?;
    let witness = crate::core::upgrade::prove_decision_answer(&operator(), OPEN_DECISION, "ship")?;
    let outcome =
        iced::futures::executor::block_on(crate::client::answer_decision(&base, &witness));
    assert!(handle.join().is_ok());
    let err = outcome.err().ok_or("404 must fail")?;
    assert!(err.into_message().contains("404"));
    Ok(())
}

#[test]
fn payload_extraction_waits_for_complete_sse_lines_and_json() {
    let open = crate::client::StreamPhase::Open;
    let ended = crate::client::StreamPhase::Ended;
    let extract = crate::client::extract_stream_payload;
    let framed = ": ping\nevent: watch\ndata: {\"rv\":7}\n\n";
    assert_eq!(extract(framed, open).as_deref(), Some("{\"rv\":7}"));
    assert_eq!(
        extract("data: partial", open),
        None,
        "unterminated SSE line waits"
    );
    assert_eq!(extract("data: partial", ended).as_deref(), Some("partial"));
    assert_eq!(extract("data:\n", open), None);
    assert_eq!(extract("{\"head_rv\":3,\"events\":[", open), None);
    assert_eq!(
        extract(" {\"head_rv\":3} \n", open).as_deref(),
        Some("{\"head_rv\":3}")
    );
    assert_eq!(
        extract("{\"broken\":", ended).as_deref(),
        Some("{\"broken\":")
    );
    assert_eq!(extract("", ended), None);
}

#[test]
fn pane_ws_url_maps_http_schemes_and_rejects_bad_input() {
    let wss = crate::client::build_pane_ws_url("https://kiln.blr.dev", "aspen3", "t2p");
    assert!(
        wss.as_deref()
            .is_some_and(|u| u.starts_with("wss://kiln.blr.dev/"))
    );
    let ws = crate::client::build_pane_ws_url("http://127.0.0.1:8095", "aspen3", "t2p");
    let expected_prefix = "ws://127.0.0.1:8095/v1/machines/aspen3/";
    assert!(
        ws.as_deref()
            .is_some_and(|u| u.starts_with(expected_prefix))
    );
    let bad_host = crate::client::build_pane_ws_url("http://127.0.0.1:8095", "Bad_Host", "t2p");
    assert_eq!(bad_host, None);
}

#[test]
fn native_watch_reads_report_browser_only_error() {
    let res =
        iced::futures::executor::block_on(crate::client::stream_watch_sse_line("http://x", 1));
    assert!(res.is_err_and(|e| e.contains("browser-only")));
}
