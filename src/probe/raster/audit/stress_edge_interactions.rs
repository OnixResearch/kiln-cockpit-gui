//! Domain 10 headless UI + interactive contract audit:
//! empty/offline error states, read-only observer RBAC, Inbox decision draft +
//! mutation audit log, Work Queue Mine/Blocked/Sort filters, Merge Queue
//! single-lane active batch + pause reason, Live Panes Rio interactive control
//! lease, and keyboard-chord / palette / framing contracts.

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const DOMAIN: &str = "stress-edge-interactions";
const VP: iced::Size = iced::Size::new(1440.0, 900.0);
const STEPS: [&str; 6] = [
    "01_empty_offline_deck",
    "02_readonly_observer_rbac",
    "03_inbox_decision_draft_audit",
    "04_work_mine_blocked_filters",
    "05_mq_single_lane_active",
    "06_panes_rio_interactive_lease",
];

fn readonly_observer_whoami() -> kiln_fleet_core::wire_types::CallerWhoamiDto {
    kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "observer@onix.dev".to_owned(),
        machine: "laptop-audit".to_owned(),
        user_login: Some("observer".to_owned()),
        token_id: Some("tok_readonly_audit".to_owned()),
        role: crate::core::TokenRole::ReadOnly,
        allowed_repos: Vec::new(),
        can_mutate_work: false,
        can_write_cairn: false,
        can_manage_projects: false,
        can_control_panes: false,
        is_admin: false,
    }
}

fn admin_caller_whoami() -> kiln_fleet_core::wire_types::CallerWhoamiDto {
    kiln_fleet_core::wire_types::CallerWhoamiDto {
        principal: "britton@onix.dev".to_owned(),
        machine: "britton-desktop".to_owned(),
        user_login: Some("britton".to_owned()),
        token_id: Some("tok_admin_audit".to_owned()),
        role: crate::core::TokenRole::Admin,
        allowed_repos: vec!["*".to_owned()],
        can_mutate_work: true,
        can_write_cairn: true,
        can_manage_projects: true,
        can_control_panes: true,
        is_admin: true,
    }
}

fn seed_audit_timeline(app: &mut crate::shell::CockpitApp) {
    let entries = [
        crate::core::upgrade::AuditDraft {
            at_ms: 1_764_852_100_000,
            actor: "britton".to_owned(),
            action: "cairn.launch_swarm".to_owned(),
            target: "onixresearch/kiln#adopt-bounded-infra-shells".to_owned(),
            fence: Some(3375),
            rv_before: 15_260,
            rv_after: Some(15_261),
            outcome: crate::core::upgrade::AuditOutcome::Succeeded,
            detail: "dispatched 3-agent swarm".to_owned(),
        },
        crate::core::upgrade::AuditDraft {
            at_ms: 1_764_852_180_000,
            actor: "britton".to_owned(),
            action: "claims.renew".to_owned(),
            target: "onixresearch/kiln-cockpit-gui:src/views".to_owned(),
            fence: Some(3374),
            rv_before: 15_261,
            rv_after: Some(15_261),
            outcome: crate::core::upgrade::AuditOutcome::Conflict,
            detail: "HTTP 409 stale rv 15261 -> 15265".to_owned(),
        },
        crate::core::upgrade::AuditDraft {
            at_ms: 1_764_852_240_000,
            actor: "britton".to_owned(),
            action: "mq.flush".to_owned(),
            target: "onixresearch/kiln:dev".to_owned(),
            fence: None,
            rv_before: 15_264,
            rv_after: None,
            outcome: crate::core::upgrade::AuditOutcome::Failed,
            detail: "train paused for emergency maintenance".to_owned(),
        },
    ];
    for draft in entries {
        let _seq = app.hud.audit.record(draft);
    }
}

fn verify_interactive_contracts(ctx: &mut DomainAuditCtx) {
    // 1. Keyboard chord `g` -> `c` switches tab to Claims.
    let mut chord_state = crate::core::upgrade::KeyChordState::default();
    let ev_g = crate::core::upgrade::WebKeyEvent {
        key: "g",
        ctrl_or_cmd: false,
        alt: false,
        shift: false,
        now_ms: 1_000,
        text_input_focused: false,
    };
    let ev_c = crate::core::upgrade::WebKeyEvent {
        key: "c",
        ctrl_or_cmd: false,
        alt: false,
        shift: false,
        now_ms: 1_200,
        text_input_focused: false,
    };
    let first = crate::core::upgrade::resolve_web_key_intent(&mut chord_state, &ev_g);
    let second = crate::core::upgrade::resolve_web_key_intent(&mut chord_state, &ev_c);
    let chord_ok = matches!(first, crate::core::upgrade::KeyIntent::None)
        && matches!(
            second,
            crate::core::upgrade::KeyIntent::JumpTab(crate::core::CockpitTab::Claims)
        );
    ctx.record_contract(
        "keyboard_chord_g_c_switches_to_claims",
        chord_ok,
        format!("first={first:?} second={second:?}"),
    );

    // 2. Command Palette open -> filter "egglog" -> execute switches tab to Egglog.
    let mut pal_app = ctx.make_app(crate::core::CockpitTab::Factory);
    engine::dispatch(
        &mut pal_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::OpenPalette),
    );
    engine::dispatch(
        &mut pal_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::PaletteQueryChanged(
            "egglog".to_owned(),
        )),
    );
    engine::dispatch(
        &mut pal_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::PaletteExecute(0)),
    );
    ctx.record_contract(
        "command_palette_filter_and_execute_navigates",
        pal_app.tab == crate::core::CockpitTab::Egglog && !pal_app.hud.palette_open,
        format!(
            "tab={:?} palette_open={}",
            pal_app.tab, pal_app.hud.palette_open
        ),
    );

    // 3. Visual Editor compact 800x600 framing invariant: starter graph top row sits at <= FIT_VIEW_PADDING + 12px.
    let ed = crate::blueprint::GraphEditorState::new_lattice_template();
    let min_screen_y = ed
        .graph()
        .nodes()
        .map(|n| ed.world_to_screen(n.x as f32, n.y as f32).1)
        .fold(f32::INFINITY, f32::min);
    let framing_ok =
        (0.0..=crate::blueprint::FIT_VIEW_PADDING + 12.0).contains(&min_screen_y);
    ctx.record_contract(
        "editor_compact_800x600_top_row_visible_above_fold",
        framing_ok,
        format!(
            "min_screen_y={min_screen_y:.1} max_allowed={:.1}",
            crate::blueprint::FIT_VIEW_PADDING + 12.0
        ),
    );

    // 4. Read-only RBAC blocks mutations while Admin permits them.
    let ro = readonly_observer_whoami();
    let admin = admin_caller_whoami();
    let ro_perms = crate::core::CallerPermissions::from_whoami(Some(&ro));
    let admin_perms = crate::core::CallerPermissions::from_whoami(Some(&admin));
    let rbac_ok = !ro_perms.can_mutate_work
        && !ro_perms.can_write_cairn
        && !ro_perms.can_control_panes
        && !ro_perms.is_admin
        && admin_perms.can_mutate_work
        && admin_perms.is_admin;
    ctx.record_contract(
        "rbac_readonly_denies_mutations_admin_allows",
        rbac_ok,
        format!(
            "ro(mutate={},admin={}) admin(mutate={},admin={})",
            ro_perms.can_mutate_work,
            ro_perms.is_admin,
            admin_perms.can_mutate_work,
            admin_perms.is_admin
        ),
    );

    // 5. Merge Queue interactive PR selection + filter dispatch updates state cleanly.
    let mut mq_probe = ctx.make_app(crate::core::CockpitTab::MergeQueue);
    mq_probe.snapshot.merge_train = ctx.dense_fallback.merge_train.clone();
    engine::dispatch(
        &mut mq_probe,
        crate::shell::Message::SelectMergeQueuePr(Some(706)),
    );
    engine::dispatch(
        &mut mq_probe,
        crate::shell::Message::SetMergeQueueFilter(crate::core::MergeQueueFilter::InFlight),
    );
    ctx.record_contract(
        "mq_interactive_pr_select_and_filter",
        mq_probe.mq_selected_pr == Some(706)
            && mq_probe.mq_filter == crate::core::MergeQueueFilter::InFlight,
        format!(
            "selected={:?} filter={:?}",
            mq_probe.mq_selected_pr, mq_probe.mq_filter
        ),
    );

    // 6. Held self-lease pane control UI shows RELEASE (not ACQUIRE) and is_controller = true.
    let self_lease = kiln_fleet_core::wire_types::PaneControlStateDto {
        machine: "britton-desktop".to_owned(),
        pane_id: "pane-lease-01".to_owned(),
        controller: Some(admin.principal.clone()),
        controller_machine: Some(admin.machine.clone()),
        fence: 42,
        expires_ms: Some(9_999_999_999_000),
        observers: vec![admin.principal.clone(), "observer@onix.dev".to_owned()],
        observer_count: 2,
    };
    let lease_ui = crate::core::derive_pane_control_ui(Some(&self_lease), Some(&admin));
    ctx.record_contract(
        "pane_control_self_lease_shows_release_not_acquire",
        lease_ui.is_controller && lease_ui.show_release && !lease_ui.show_acquire,
        format!(
            "pill='{}' ctrl={} rel={} acq={}",
            lease_ui.pill_label,
            lease_ui.is_controller,
            lease_ui.show_release,
            lease_ui.show_acquire
        ),
    );
}

#[test]
#[ignore = "headless stress/edge/interaction UI audit; orchestrated by Lattice"]
fn audit_stress_edge_interactions_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env(DOMAIN)?;
    verify_interactive_contracts(&mut ctx);

    // Step 1: Completely empty snapshot + offline coordinator error on Command Deck.
    let mut empty_app = ctx.make_app(crate::core::CockpitTab::Factory);
    empty_app.snapshot = crate::core::CockpitSnapshot::default();
    empty_app.snapshot.error =
        Some("coordinator unreachable: connection refused (127.0.0.1:8095)".to_owned());
    empty_app.gauges.set_targets(&empty_app.snapshot.machines);
    engine::dispatch(&mut empty_app, crate::shell::Message::Noop);
    ctx.capture_step("01_empty_offline_deck", &empty_app, VP, 0.0)?;

    // Step 2: Read-only observer RBAC on Claims view (destructive controls cleanly disabled).
    let mut ro_app = ctx.make_app(crate::core::CockpitTab::Claims);
    ro_app.snapshot.whoami = Some(readonly_observer_whoami());
    if ro_app.snapshot.claims.is_empty() {
        ro_app.snapshot.claims = ctx.dense_fallback.claims.clone();
    }
    engine::dispatch(&mut ro_app, crate::shell::Message::Noop);
    ctx.capture_step("02_readonly_observer_rbac", &ro_app, VP, 0.0)?;

    // Step 3: Inbox with open decision draft typed + populated filtered Audit Timeline.
    let mut inbox_app = ctx.make_app(crate::core::CockpitTab::Inbox);
    if inbox_app.snapshot.decisions.is_empty() {
        inbox_app.snapshot.decisions = ctx.dense_fallback.decisions.clone();
    }
    let decision_id = inbox_app
        .snapshot
        .decisions
        .first()
        .map_or_else(|| "dec-audit-01".to_owned(), |d| d.id.clone());
    engine::dispatch(
        &mut inbox_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::DecisionDraftChanged {
            id: decision_id,
            text: "Approve after confirming all 10 Lattice audit domains PASS.".to_owned(),
        }),
    );
    seed_audit_timeline(&mut inbox_app);
    engine::dispatch(
        &mut inbox_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::AuditFilterChanged(
            "britton".to_owned(),
        )),
    );
    ctx.capture_step("03_inbox_decision_draft_audit", &inbox_app, VP, 0.0)?;

    // Step 4: Work Queue with MINE ONLY + Blocked filter + Repo sort + Fairness strip.
    let mut work_app = ctx.make_app(crate::core::CockpitTab::Work);
    if work_app.snapshot.fairness.is_none() {
        work_app.snapshot.fairness = ctx.dense_fallback.fairness.clone();
    }
    work_app.work_mine_only = true;
    engine::dispatch(
        &mut work_app,
        crate::shell::Message::SetWorkStatusFilter(crate::core::WorkStatusFilter::Blocked),
    );
    engine::dispatch(&mut work_app, crate::shell::Message::CycleWorkSortMode);
    ctx.capture_step("04_work_mine_blocked_filters", &work_app, VP, 0.0)?;

    // Step 5: Merge Queue single-lane active speculative batch (non-bisect) + InFlight + pause reason.
    let mut mq_app = ctx.make_app(crate::core::CockpitTab::MergeQueue);
    let mut mt = ctx
        .dense_fallback
        .merge_train
        .clone()
        .ok_or_else(|| "dense_fallback missing merge_train".to_owned())?;
    mt.bisect = None;
    mt.active_batch_is_bisect = false;
    mt.active_batch_id = Some("batch-spec-042".to_owned());
    mq_app.snapshot.merge_train = Some(mt);
    engine::dispatch(
        &mut mq_app,
        crate::shell::Message::SetMergeQueueFilter(crate::core::MergeQueueFilter::InFlight),
    );
    engine::dispatch(
        &mut mq_app,
        crate::shell::Message::MergeQueuePauseReasonChanged(
            "holding merge train during lockstep aspen3 deploy".to_owned(),
        ),
    );
    ctx.capture_step("05_mq_single_lane_active", &mq_app, VP, 0.0)?;

    // Step 6: Live Panes Rio INTERACT mode + active self-held control lease + quick-send input.
    let mut panes_app = ctx.make_app(crate::core::CockpitTab::Panes);
    let admin = admin_caller_whoami();
    panes_app.snapshot.whoami = Some(admin.clone());
    let session =
        crate::tty::HcRioSession::new_headless_http_snapshot(&crate::tty::HeadlessSnapshotSpec {
            machine: "britton-desktop",
            pane_id: "pane-lease-01",
            connection_id: "local",
            cols: 120,
            rows: 32,
            sample_output: "\x1b[1;32m[INTERACTIVE LEASE HELD F42]\x1b[0m $ cargo test --lib --locked\r\ntest result: ok. 248 passed; 0 failed\r\n",
        })?;
    panes_app.rio_session = Some(session);
    panes_app.rio_interactive = true;
    panes_app.rio_focused = true;
    panes_app.rio_quick_send = "kiln-factory-smoke".to_owned();
    panes_app.pane_control = Some(kiln_fleet_core::wire_types::PaneControlStateDto {
        machine: "britton-desktop".to_owned(),
        pane_id: "pane-lease-01".to_owned(),
        controller: Some(admin.principal.clone()),
        controller_machine: Some(admin.machine.clone()),
        fence: 42,
        expires_ms: Some(9_999_999_999_000),
        observers: vec![admin.principal, "observer@onix.dev".to_owned()],
        observer_count: 2,
    });
    engine::dispatch(&mut panes_app, crate::shell::Message::Noop);
    ctx.capture_step("06_panes_rio_interactive_lease", &panes_app, VP, 1.0)?;

    ctx.finish()
}

#[test]
#[ignore = "headless stress/edge/interaction comparison; orchestrated by Lattice"]
fn audit_stress_edge_interactions_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 5] = [
        ("empty_offline_vs_readonly_rbac", 0, 1),
        ("readonly_rbac_vs_inbox_audit", 1, 2),
        ("inbox_audit_vs_work_mine_blocked", 2, 3),
        ("work_mine_blocked_vs_mq_single_lane", 3, 4),
        ("mq_single_lane_vs_rio_interactive_lease", 4, 5),
    ];
    run_domain_compare(DOMAIN, &STEPS, &transitions)
}
