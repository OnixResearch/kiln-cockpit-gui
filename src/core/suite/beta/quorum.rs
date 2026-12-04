#[test]
fn prompt_capture_endpoint_and_pane_subtitle_helpers() {
    let prompt_payload = crate::core::build_attempt_prompt_payload("  status update?  ");
    assert_eq!(
        prompt_payload,
        Ok(serde_json::json!({ "text": "status update?" }))
    );
    assert!(crate::core::build_attempt_prompt_payload("   ").is_err());
    assert!(crate::core::build_attempt_prompt_payload("bad\x00ctrl").is_err());

    assert_eq!(
        crate::core::build_pane_capture_subpath(
            "aspen3",
            "w1:p1",
            crate::core::DEFAULT_PANE_CAPTURE_LINES
        ),
        Ok("/machines/aspen3/windows/w1:p1/capture?lines=40".to_owned())
    );
    assert_eq!(
        crate::core::build_pane_capture_subpath("aspen3", "w1:p1", 0),
        Ok("/machines/aspen3/windows/w1:p1/capture?lines=1".to_owned())
    );
    assert!(crate::core::build_pane_capture_subpath("bad/host", "w1:p1", 40).is_err());
    assert!(crate::core::build_pane_capture_subpath("aspen3", "bad/pane", 40).is_err());

    assert_eq!(
        crate::core::resolve_egglog_url(crate::core::DEFAULT_LOCAL_URL),
        format!("{}/api/verify/egglog", crate::core::DEFAULT_REMOTE_URL)
    );
    assert_eq!(
        crate::core::resolve_egglog_url("https://staging.kiln.dev/"),
        "https://staging.kiln.dev/api/verify/egglog"
    );

    assert_eq!(
        crate::core::format_endpoint_label(crate::core::DEFAULT_LOCAL_URL),
        "LOCAL :8095"
    );
    assert_eq!(
        crate::core::format_endpoint_label(crate::core::DEFAULT_REMOTE_URL),
        "KILN.BLR.DEV"
    );
    assert_eq!(
        crate::core::format_endpoint_label("http://100.110.43.11:8095"),
        "100.110.43.11:8095"
    );

    assert_eq!(
        crate::core::format_pane_subtitle("", ""),
        "Observed Herdr pane (click CAPTURE for live output)"
    );
    assert_eq!(crate::core::format_pane_subtitle("bash", ""), "bash");
    assert_eq!(crate::core::format_pane_subtitle("", "editor"), "editor");
    assert_eq!(crate::core::format_pane_subtitle("omp", "omp"), "omp");
    assert_eq!(
        crate::core::format_pane_subtitle("omp", "kiln"),
        "omp  —  kiln"
    );
}

#[test]
fn work_filter_egglog_classifier_and_claim_delta_helpers() {
    let blocked_work = crate::core::WorkRow {
        repository: "onixresearch/kiln".to_owned(),
        title: "fix race".to_owned(),
        priority: 50,
        blocked: true,
        interactive: false,
        ..crate::core::WorkRow::default()
    };
    assert!(crate::core::work_matches_filter(
        &blocked_work,
        None,
        "blocked"
    ));
    assert!(crate::core::work_matches_filter(&blocked_work, None, "p50"));
    assert!(!crate::core::work_matches_filter(
        &blocked_work,
        None,
        "ready"
    ));

    assert_eq!(
        crate::core::classify_egglog_output(r#"{"receipt":{"verdict":"verified"}}"#),
        (crate::core::SignalTone::Success, "VERIFIED")
    );
    assert_eq!(
        crate::core::classify_egglog_output(r#"{"verdict":"counterexample"}"#),
        (crate::core::SignalTone::Warning, "COUNTEREXAMPLE")
    );
    assert_eq!(
        crate::core::classify_egglog_output("Invalid JSON: EOF"),
        (crate::core::SignalTone::Danger, "ERROR")
    );

    let narrow = serde_json::json!({
        "identity": "c-narrow",
        "scope": { "target": { "repository": "onixresearch/kiln" }, "path": { "path": "crates/kiln-fleet" } },
        "holder": { "tool": "antigravity", "host": "britton-desktop" },
        "fence": 77,
        "purpose": "test narrow"
    });
    let row = crate::core::schema::parse_claim_row_from_value(&narrow, "c-narrow");
    assert_eq!(
        row.as_ref().map(|r| r.scope.as_str()),
        Some("onixresearch/kiln crates/kiln-fleet")
    );

    let whole = serde_json::json!({
        "identity": "c-whole",
        "scope": { "target": { "machine": "aspen3" }, "path": "whole" },
        "holder": { "tool": "onix-deploy", "host": "britton-desktop" },
        "fence": 78,
        "purpose": "deploy"
    });
    let row_whole = crate::core::schema::parse_claim_row_from_value(&whole, "c-whole");
    assert_eq!(
        row_whole.as_ref().map(|r| r.scope.as_str()),
        Some("aspen3 .")
    );
}

#[test]
fn herdr_five_state_badges_and_attention_ranking_match_herdr_app() {
    assert_eq!(
        crate::core::classify_herdr_pane_badge(Some("blocked"), true),
        ("BLOCKED", crate::core::SignalTone::Danger)
    );
    assert_eq!(
        crate::core::classify_herdr_pane_badge(Some("Blocked"), false),
        ("BLOCKED", crate::core::SignalTone::Danger)
    );
    assert_eq!(
        crate::core::classify_herdr_pane_badge(Some("working"), true),
        ("WORKING", crate::core::SignalTone::Warning)
    );
    assert_eq!(
        crate::core::classify_herdr_pane_badge(Some("idle"), false),
        ("DONE", crate::core::SignalTone::Info)
    );
    assert_eq!(
        crate::core::classify_herdr_pane_badge(Some("done"), true),
        ("DONE", crate::core::SignalTone::Info)
    );
    assert_eq!(
        crate::core::classify_herdr_pane_badge(Some("idle"), true),
        ("IDLE", crate::core::SignalTone::Success)
    );
    assert_eq!(
        crate::core::classify_herdr_pane_badge(Some("unknown"), true),
        ("SHELL", crate::core::SignalTone::Queued)
    );
    assert_eq!(
        crate::core::classify_herdr_pane_badge(None, true),
        ("SHELL", crate::core::SignalTone::Queued)
    );

    let ranks = [
        crate::core::herdr_attention_rank(Some("blocked"), true),
        crate::core::herdr_attention_rank(Some("working"), true),
        crate::core::herdr_attention_rank(Some("idle"), false),
        crate::core::herdr_attention_rank(Some("done"), true),
        crate::core::herdr_attention_rank(Some("idle"), true),
        crate::core::herdr_attention_rank(Some("unknown"), true),
        crate::core::herdr_attention_rank(None, true),
    ];
    assert_eq!(ranks, [0, 1, 2, 2, 3, 4, 4]);
}

#[test]
fn deduplicates_pane_subtitle_and_omits_focused_text() {
    let dup_home = crate::core::HerdrPaneMeta {
        machine: "aspen3".to_owned(),
        pane_id: "t2p".to_owned(),
        terminal_title_stripped: Some("~".to_owned()),
        cwd: Some("/home/brittonr".to_owned()),
        focused: true,
        ..crate::core::HerdrPaneMeta::default()
    };
    assert_eq!(
        crate::core::format_herdr_pane_subtitle(Some(&dup_home), "", ""),
        "~"
    );

    let dup_raw_path = crate::core::HerdrPaneMeta {
        machine: "aspen3".to_owned(),
        pane_id: "t3p".to_owned(),
        pane_label: Some("/home/brittonr".to_owned()),
        foreground_cwd: Some("/home/brittonr".to_owned()),
        focused: true,
        ..crate::core::HerdrPaneMeta::default()
    };
    assert_eq!(
        crate::core::format_herdr_pane_subtitle(Some(&dup_raw_path), "", ""),
        "/home/brittonr"
    );

    let distinct = crate::core::HerdrPaneMeta {
        machine: "aspen3".to_owned(),
        pane_id: "t4p".to_owned(),
        terminal_title_stripped: Some("cargo test".to_owned()),
        agent: Some("codex".to_owned()),
        cwd: Some("/home/brittonr/git/kiln".to_owned()),
        focused: true,
        ..crate::core::HerdrPaneMeta::default()
    };
    let sub = crate::core::format_herdr_pane_subtitle(Some(&distinct), "", "");
    assert_eq!(sub, "cargo test  ·  codex  ·  ~/git/kiln");
    assert!(!sub.contains("FOCUSED"));
}

#[test]
fn herdr_core_osc7501_badges_elapsed_age_and_blocked_inbox_items() {
    let perm_meta = crate::core::HerdrPaneMeta {
        machine: "aspen3".to_owned(),
        pane_id: "t11".to_owned(),
        agent_status: Some("blocked".to_owned()),
        agent: Some("claude".to_owned()),
        status_kind: Some("permission".to_owned()),
        status_msg: Some("Allow cargo test?".to_owned()),
        status_ms: Some(1_000_000),
        turn: Some(45),
        unseen_turns: Some(3),
        foreground_cmd: Some("cargo".to_owned()),
        osc7501_reported: Some(true),
        ..crate::core::HerdrPaneMeta::default()
    };
    assert_eq!(
        crate::core::format_herdr_status_badge(Some(&perm_meta)),
        ("BLOCKED · PERM".to_owned(), crate::core::SignalTone::Danger)
    );
    let sub = crate::core::format_herdr_pane_subtitle(Some(&perm_meta), "", "");
    assert!(sub.contains("Allow cargo test?"), "sub={sub}");
    assert!(sub.contains("[cargo]"), "sub={sub}");

    let working_meta = crate::core::HerdrPaneMeta {
        agent_status: Some("working".to_owned()),
        status_progress: Some(72),
        ..crate::core::HerdrPaneMeta::default()
    };
    assert_eq!(
        crate::core::format_herdr_status_badge(Some(&working_meta)),
        ("WORKING · 72%".to_owned(), crate::core::SignalTone::Warning)
    );

    let err_meta = crate::core::HerdrPaneMeta {
        agent_status: Some("error".to_owned()),
        ..crate::core::HerdrPaneMeta::default()
    };
    assert_eq!(
        crate::core::format_herdr_status_badge(Some(&err_meta)),
        ("ERROR".to_owned(), crate::core::SignalTone::Danger)
    );
    assert_eq!(crate::core::herdr_attention_rank(Some("error"), true), 0);

    // Deterministic elapsed formatting including clock-skew clamping.
    assert_eq!(crate::core::format_herdr_elapsed_age(10_000, 5_000), "0s");
    assert_eq!(crate::core::format_herdr_elapsed_age(0, 45_000), "45s");
    assert_eq!(crate::core::format_herdr_elapsed_age(0, 180_000), "3m");
    assert_eq!(crate::core::format_herdr_elapsed_age(0, 7_200_000), "2h");

    // Blocked Herdr pane surfaces in Inbox with Critical urgency + status_msg.
    let mut snap = crate::core::CockpitSnapshot::default();
    snap.pane_meta.insert(
        crate::core::pane_meta_key("aspen3", "t11"),
        perm_meta,
    );
    let inbox = crate::core::upgrade::build_inbox_items(&snap);
    assert_eq!(inbox.len(), 1);
    let first = inbox.first().unwrap_or_else(|| unreachable!("expected 1 item"));
    assert_eq!(first.kind, crate::core::upgrade::InboxItemKind::BlockedPane);
    assert_eq!(first.urgency, crate::core::upgrade::InboxUrgency::Critical);
    assert!(first.title.contains("[PERM]"), "title={}", first.title);
    assert_eq!(first.detail, "Allow cargo test?");
}

#[test]
fn rex_backend_ports_osc7577_resume_and_multi_record_osc7501_roundtrip() {
    let bulk_json = serde_json::json!({
        "rv": 9,
        "cached_at_ms": 1_735_000_000_000_u64,
        "hosts": [{
            "machine": "britton-desktop",
            "cached_at_ms": 1_735_000_000_000_u64,
            "stale": false,
            "windows": [{
                "pane_id": "block:01234567-89ab-cdef-0123-456789abcde1",
                "workspace_id": "kiln-dev",
                "tab_id": "window:aaaa",
                "agent_status": "blocked",
                "agent": "claude",
                "status_kind": "permission",
                "status_msg": "Allow rex deploy?",
                "status_progress": 80,
                "status_ms": 1_735_000_000_000_u64,
                "osc7501_reported": true,
                "backend": "rex",
                "listening_ports": [3000, 8095],
                "resume_program": "claude",
                "status_records_count": 3
            }]
        }]
    });
    let (panes, meta_map) = crate::core::parse_bulk_windows_json(&bulk_json)
        .unwrap_or_else(|| unreachable!("valid Rex bulk response must parse"));
    assert_eq!(panes.len(), 1);
    let key = crate::core::pane_meta_key(
        "britton-desktop",
        "block:01234567-89ab-cdef-0123-456789abcde1",
    );
    let meta = meta_map
        .get(&key)
        .unwrap_or_else(|| unreachable!("missing Rex pane meta"));
    assert_eq!(meta.backend.as_deref(), Some("rex"));
    assert_eq!(meta.listening_ports, vec![3000, 8095]);
    assert_eq!(meta.resume_program.as_deref(), Some("claude"));
    assert_eq!(meta.status_records_count, Some(3));
    assert_eq!(meta.osc7501_reported, Some(true));

    // Pane stream URL builder accepts Rex `block:<uuid>` handles cleanly.
    let stream_url = crate::core::build_pane_stream_subpath(
        "britton-desktop",
        "block:01234567-89ab-cdef-0123-456789abcde1",
        200,
        true,
    );
    assert!(stream_url.is_ok(), "stream_url={stream_url:?}");
}
