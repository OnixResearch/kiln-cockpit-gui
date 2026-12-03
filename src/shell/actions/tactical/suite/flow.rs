//! Decision answers, mutation audit recording, and log search / range permalinks.

fn seed_decision(app: &mut crate::shell::CockpitApp) {
    app.snapshot
        .decisions
        .push(crate::core::upgrade::FleetDecisionRow {
            id: "dec-42".to_owned(),
            attempt_id: Some("att-7".to_owned()),
            machine: Some("aspen3".to_owned()),
            question: "Proceed with the schema migration?".to_owned(),
            options: vec!["yes".to_owned(), "no".to_owned()],
            status: "open".to_owned(),
            created_ms: Some(1),
        });
}

#[test]
fn decision_answer_stages_confirms_and_audits_with_rv() -> Result<(), String> {
    let mut app = super::populated(crate::core::CockpitTab::Inbox)?;
    seed_decision(&mut app);
    super::send(&mut app, crate::shell::UiMsg::DecisionDraftChanged {
        id: "dec-42".to_owned(),
        text: "yes, after backup".to_owned(),
    });
    super::send(&mut app, crate::shell::UiMsg::SubmitDecisionAnswer {
        id: "dec-42".to_owned(),
        text: "yes, after backup".to_owned(),
    });
    assert!(matches!(
        &app.pending,
        Some(crate::core::PendingMutation::AnswerDecision { witness })
            if witness.decision_id() == "dec-42"
    ));
    drop(app.update(crate::shell::Message::ConfirmMutation));
    let rv_before = app.snapshot.head_rv;
    assert!(app.hud.pending_audit_meta.is_some());
    let ep = app.endpoint_gen;
    drop(app.update(crate::shell::Message::MutationFinished(
        ep,
        Ok(crate::client::MutationOutcome::text("Answered decision dec-42.".to_owned())),
    )));
    assert!(app.hud.pending_audit_meta.is_none());
    assert!(!app.hud.decision_drafts.contains_key("dec-42"));
    let mut fresh = app.snapshot.clone();
    fresh.head_rv = rv_before.saturating_add(3);
    drop(app.update(crate::shell::Message::SnapshotLoaded(ep, Box::new(fresh))));
    let entries = app.hud.audit.filtered("answer");
    let entry = entries.first().ok_or("audit entry recorded")?;
    assert_eq!(entry.rv_before, rv_before);
    assert_eq!(entry.rv_after, Some(rv_before.saturating_add(3)));
    assert_eq!(entry.outcome, crate::core::upgrade::AuditOutcome::Succeeded);
    assert!(app.hud.audit.format_export().contains("ANSWER"));
    Ok(())
}

#[test]
fn rejected_decision_answer_and_failed_mutation_are_recorded() -> Result<(), String> {
    let mut app = super::populated(crate::core::CockpitTab::Inbox)?;
    super::send(&mut app, crate::shell::UiMsg::SubmitDecisionAnswer {
        id: "dec-42".to_owned(),
        text: "   ".to_owned(),
    });
    assert!(app.pending.is_none(), "empty answers are refused by the proof");
    assert!(app.notice.as_deref().is_some_and(|n| n.contains("empty")));

    seed_decision(&mut app);
    super::send(&mut app, crate::shell::UiMsg::SubmitDecisionAnswer {
        id: "dec-42".to_owned(),
        text: "no".to_owned(),
    });
    drop(app.update(crate::shell::Message::ConfirmMutation));
    let ep = app.endpoint_gen;
    drop(app.update(crate::shell::Message::MutationFinished(
        ep,
        Err(crate::client::MutationError::Message("HTTP 500".to_owned())),
    )));
    let failed = app.hud.audit.filtered("failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed.first().map(|e| e.rv_after), Some(None));
    Ok(())
}

fn seed_log(app: &mut crate::shell::CockpitApp) -> Result<String, String> {
    let job = app
        .snapshot
        .slurm_status
        .as_ref()
        .and_then(|s| s.jobs.first())
        .cloned()
        .ok_or("seeded slurm job")?;
    let id = job.external_ref.clone();
    app.work_sub_view = crate::core::WorkQueueSubView::LiveSlurm;
    app.slurm_selected_job_id = Some(id.clone());
    app.slurm_log_stream = crate::core::SlurmLogStream::Stdout;
    app.slurm_job_detail = Some(crate::core::SlurmJobDetailView {
        job,
        stdout_tail: Some("=== Build ===\ncompiling a\ncompiling b\nwarning: x\ndone\n".to_owned()),
        stderr_tail: None,
    });
    Ok(id)
}

#[test]
fn log_search_range_and_permalink_follow_the_hash_route() -> Result<(), String> {
    let mut app = super::populated(crate::core::CockpitTab::Work)?;
    let id = seed_log(&mut app)?;
    drop(app.update(crate::shell::Message::Noop));
    super::send(&mut app, crate::shell::UiMsg::LogSelectLine(2));
    super::send(&mut app, crate::shell::UiMsg::LogSelectLine(4));
    assert_eq!(app.hud.log_range, Some((2, 4)));
    assert_eq!(
        crate::core::upgrade::format_route(&app.current_route()),
        crate::core::upgrade::format_log_permalink(&id, Some((2, 4)))
    );
    let doc = app.log_document().ok_or("log document")?;
    assert_eq!(
        crate::core::upgrade::extract_line_range(&doc.lines, 2, 4),
        "compiling a\ncompiling b\nwarning: x"
    );
    super::send(&mut app, crate::shell::UiMsg::LogSearchChanged("compiling".to_owned()));
    let visible = crate::core::upgrade::filter_log_lines(
        &doc.lines,
        &app.hud.log_collapsed,
        &app.hud.log_search,
    );
    assert_eq!(visible.len(), 2);
    super::send(&mut app, crate::shell::UiMsg::LogCopyPermalink);
    assert!(app.notice.as_deref().is_some_and(|n| n.ends_with("#L2-4")));
    super::send(&mut app, crate::shell::UiMsg::LogToggleSection(0));
    assert!(app.hud.log_collapsed.contains(&0));
    super::send(&mut app, crate::shell::UiMsg::LogSelectLine(3));
    super::send(&mut app, crate::shell::UiMsg::LogSelectLine(3));
    assert_eq!(app.hud.log_range, None, "re-clicking the anchor clears the range");

    let route = crate::core::upgrade::parse_route(&format!("#/slurm/job/{id}#L3-5"))
        .ok_or("route parses")?;
    super::send(&mut app, crate::shell::UiMsg::ApplyRoute(route));
    assert_eq!(app.hud.log_range, Some((3, 5)));
    assert_eq!(app.tab, crate::core::CockpitTab::Work);
    Ok(())
}
