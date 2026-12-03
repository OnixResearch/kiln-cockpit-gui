//! Domain 6 headless UI + contract audit:
//! `01 COMMAND DECK` Action Inspector, Structured Slurm Log Viewer (`src/views/logs/*`),
//! simultaneous multi-banner notification tray (`Confirm` + `Conflict` + `Error` + `Notice`),
//! collapsed rail (`<<`) + Debug HUD (`DBG`), and `800x600` compact responsive breakpoints.

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const STEPS: [&str; 6] = [
    "01_deck_action_inspector",
    "02_slurm_structured_log_viewer",
    "03_banner_tray_confirm_conflict",
    "04_collapsed_rail_and_debug_hud",
    "05_responsive_800x600_mq",
    "06_responsive_800x600_editor",
];

const SAMPLE_STRUCTURED_LOG: &str = "\
=== STAGE 1: FETCH & CHECKOUT ===
[15:01:02] cloning onixresearch/kiln at rev aa96189e
[15:01:03] \x1b[32mPASS\x1b[0m checkout clean (0 dirty files)
=== STAGE 2: CARGO TEST & CLIPPY ===
[15:01:10] running 245 tests
[15:01:18] \x1b[32mPASS\x1b[0m all 245 unit tests passed
[15:01:19] \x1b[33mWARN\x1b[0m 12 ignored live-audit tests skipped
=== STAGE 3: VERIFY GATE ===
[15:01:22] \x1b[32mPASS\x1b[0m kiln-factory-smoke green
";

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-chrome-logs-responsive.ncl"]
fn audit_chrome_logs_responsive_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env("chrome-logs-responsive")?;
    let vp = iced::Size::new(1440.0, 960.0);
    let compact_vp = iced::Size::new(800.0, 600.0);

    // 1. 01 COMMAND DECK with live Action Deck inspecting a pane + inline terminal tail
    let mut deck_app = ctx.make_app(crate::core::CockpitTab::Factory);
    let target_machine = deck_app
        .snapshot
        .machines
        .first()
        .map_or_else(|| "britton-desktop".to_owned(), |m| m.name.clone());
    deck_app.hud.deck_pane_preview = Some((
        target_machine.clone(),
        "pane-01".to_owned(),
        vec![
            "$ cargo test --lib --locked".to_owned(),
            "test result: ok. 245 passed; 0 failed".to_owned(),
            "$ kiln-factory-smoke".to_owned(),
            "ALL KILN FACTORY CHECKS PASSED".to_owned(),
        ],
    ));
    engine::dispatch(
        &mut deck_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::DeckSelect(
            crate::core::factory::DeckFocus::Pane {
                machine: target_machine,
                pane_id: "pane-01".to_owned(),
            },
        )),
    );
    ctx.capture_step("01_deck_action_inspector", &deck_app, vp, 0.0)?;

    // 2. Structured Slurm Log Viewer (ANSI, section pills, search filter, line range L2-L6)
    let mut log_app = ctx.make_app(crate::core::CockpitTab::Work);
    engine::dispatch(
        &mut log_app,
        crate::shell::Message::SetWorkSubView(crate::core::WorkQueueSubView::LiveSlurm),
    );
    let sample_job = ctx
        .dense_fallback
        .slurm_status
        .as_ref()
        .and_then(|s| s.jobs.first())
        .cloned()
        .ok_or_else(|| "dense_fallback missing sample Slurm job".to_owned())?;
    log_app.slurm_selected_job_id = Some(sample_job.external_ref.clone());
    log_app.slurm_job_detail = Some(crate::core::SlurmJobDetailView {
        job: sample_job.clone(),
        stdout_tail: Some(SAMPLE_STRUCTURED_LOG.to_owned()),
        stderr_tail: Some("[15:01:19] note: strict clippy clean\n".to_owned()),
    });
    log_app.hud.reset_log_view(Some(sample_job.external_ref));
    engine::dispatch(
        &mut log_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::LogSearchChanged("PASS".to_owned())),
    );
    engine::dispatch(
        &mut log_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::LogSelectLine(2)),
    );
    engine::dispatch(
        &mut log_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::LogSelectLine(6)),
    );
    let log_range_ok = log_app.hud.log_range == Some((2, 6)) && log_app.hud.log_search == "PASS";
    ctx.record_contract(
        "log_viewer_sections_and_range_ok",
        log_range_ok,
        format!(
            "search='{}' range={:?}",
            log_app.hud.log_search, log_app.hud.log_range
        ),
    );
    ctx.capture_step("02_slurm_structured_log_viewer", &log_app, vp, 0.35)?;

    // 3. Simultaneous Banner Tray: Confirm + Conflict + Snapshot Error + Notice
    let mut tray_app = ctx.make_app(crate::core::CockpitTab::Claims);
    let auth = tray_app.caller_auth_context();
    let pause_witness = crate::core::prove_dispatch_toggle(&auth, "running", true);
    if let Ok(witness) = pause_witness {
        tray_app.pending = Some(crate::core::PendingMutation::DispatchPause { witness });
    }
    tray_app.conflict_banner = Some(crate::core::ConflictBanner {
        kind: crate::core::ConflictKind::FleetCas,
        title: "CONFLICT · STALE RV (409)".to_owned(),
        detail: "Server advanced to RV 10912 while staging mutation; click RELOAD LATEST."
            .to_owned(),
        current_rv: Some(10_912),
        current_blake3: None,
        holder: Some("antigravity@aspen3".to_owned()),
    });
    tray_app.snapshot.error =
        Some("Transient watch stream reconnect (auto-retrying in 2s)".to_owned());
    tray_app.notice =
        Some("Audit probe notice: all 4 banner tray slots rendered simultaneously.".to_owned());
    let all_four_present = tray_app.pending.is_some()
        && tray_app.conflict_banner.is_some()
        && tray_app.snapshot.error.is_some()
        && tray_app.notice.is_some();
    ctx.record_contract(
        "banner_tray_all_4_simultaneous_ok",
        all_four_present,
        format!("all_four_present={all_four_present}"),
    );
    ctx.capture_step("03_banner_tray_confirm_conflict", &tray_app, vp, 0.0)?;

    // 4. Collapsed Navigation Rail (<<) + Debug HUD (DBG)
    let mut rail_app = ctx.make_app(crate::core::CockpitTab::Machines);
    engine::dispatch(
        &mut rail_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::ToggleRail),
    );
    engine::dispatch(
        &mut rail_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::ToggleDebug),
    );
    ctx.record_contract(
        "rail_compact_and_debug_hud_active",
        rail_app.hud.rail_compact && rail_app.hud.debug_hud,
        format!(
            "rail_compact={} debug_hud={}",
            rail_app.hud.rail_compact, rail_app.hud.debug_hud
        ),
    );
    ctx.capture_step("04_collapsed_rail_and_debug_hud", &rail_app, vp, 0.0)?;

    // 5. Compact 800x600 Responsive Breakpoint on 06 MERGE QUEUE
    let mut mq_compact = ctx.make_app(crate::core::CockpitTab::MergeQueue);
    mq_compact.snapshot.merge_train = ctx.dense_fallback.merge_train.clone();
    engine::dispatch(&mut mq_compact, crate::shell::Message::Noop);
    ctx.capture_step("05_responsive_800x600_mq", &mq_compact, compact_vp, 0.0)?;

    // 6. Compact 800x600 Responsive Breakpoint on 09 VISUAL EDITOR
    let mut ed_compact = ctx.make_app(crate::core::CockpitTab::Editor);
    engine::dispatch(
        &mut ed_compact,
        crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Lattice),
    );
    ctx.capture_step(
        "06_responsive_800x600_editor",
        &ed_compact,
        compact_vp,
        0.0,
    )?;

    ctx.finish()
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-chrome-logs-responsive.ncl"]
fn audit_chrome_logs_responsive_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 4] = [
        ("deck_vs_slurm_log_viewer", 0, 1),
        ("banner_tray_vs_collapsed_rail", 2, 3),
        ("compact_mq_vs_compact_editor", 4, 5),
        ("deck_vs_banner_tray", 0, 2),
    ];
    run_domain_compare("chrome-logs-responsive", &STEPS, &transitions)
}
