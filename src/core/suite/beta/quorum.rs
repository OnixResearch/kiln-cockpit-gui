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
