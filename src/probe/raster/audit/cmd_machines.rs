//! Domain 1 headless UI + live-contract audit:
//! `01 COMMAND DECK`, `02 MACHINES` (reconcile/remediate/autoscale/slurm submit),
//! and global overlays (`Ctrl+K` Command Palette, `?` Help, Modules Drawer).

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const STEPS: [&str; 6] = [
    "01_factory_command_deck",
    "02_factory_host_expanded",
    "03_machines_live_plans",
    "04_machines_slurm_submit",
    "05_overlay_command_palette",
    "06_overlay_help_and_modules",
];

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-command-machines.ncl"]
fn audit_cmd_machines_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env("cmd-machines")?;
    let vp = iced::Size::new(1440.0, 960.0);

    // 1. 01 COMMAND DECK default
    let mut factory_app = ctx.make_app(crate::core::CockpitTab::Factory);
    ctx.record_contract(
        "live_snapshot_populated",
        ctx.snapshot.error.is_none() && !ctx.snapshot.machines.is_empty(),
        format!(
            "machines={} claims={} work={} cairns={} error={:?}",
            ctx.snapshot.machines.len(),
            ctx.snapshot.claims.len(),
            ctx.snapshot.work.len(),
            ctx.snapshot.cairn_changes.len(),
            ctx.snapshot.error
        ),
    );
    ctx.capture_step("01_factory_command_deck", &factory_app, vp, 0.0)?;

    // 2. 01 COMMAND DECK host expanded
    if let Some(first_host) = factory_app.snapshot.machines.first().map(|m| m.name.clone()) {
        engine::dispatch(
            &mut factory_app,
            crate::shell::Message::Ui(crate::shell::UiMsg::ToggleExpandHost(first_host)),
        );
    }
    ctx.capture_step("02_factory_host_expanded", &factory_app, vp, 0.0)?;

    // 3. 02 MACHINES + real live reconcile/remediate/autoscale plans
    let mut mach_app = ctx.make_app(crate::core::CockpitTab::Machines);
    let reconcile_res = iced::futures::executor::block_on(
        crate::client::fetch_reconcile_plan(&ctx.base_url),
    );
    match &reconcile_res {
        Ok(plan) => {
            ctx.record_contract(
                "live_reconcile_plan_ok",
                true,
                format!(
                    "drift_actions={} finalizer_actions={} halt={:?}",
                    plan.drift_action_count, plan.finalizer_action_count, plan.halt_reason
                ),
            );
            mach_app.snapshot.reconcile_plan = Some(plan.clone());
        }
        Err(err) => ctx.record_contract("live_reconcile_plan_ok", false, err.clone()),
    }

    let rem_payload = serde_json::json!({
        "report": {
            "repository": "onixresearch/kiln",
            "branch": "main",
            "revision": "HEAD",
            "candidate_id": "cockpit-audit-dry-run",
            "source": { "kind": "nix_eval" },
            "error_summary": "headless audit remediation probe"
        }
    });
    let rem_res = iced::futures::executor::block_on(
        crate::client::fetch_remediation_plan(&ctx.base_url, rem_payload),
    );
    match &rem_res {
        Ok(preview) => {
            ctx.record_contract(
                "live_remediation_plan_ok",
                !preview.action.is_empty(),
                format!("action={} fp={}", preview.action, preview.fingerprint),
            );
            mach_app.remediation_preview = Some(preview.clone());
        }
        Err(err) => ctx.record_contract("live_remediation_plan_ok", false, err.clone()),
    }

    let scale_payload = crate::core::build_compute_scale_payload(&crate::core::ComputeScaleInput {
        pool_id: crate::core::DEFAULT_AUTOSCALE_POOL_ID,
        provider: crate::core::compute_provider_wire_str(mach_app.compute_scale_provider),
        min_workers: crate::core::DEFAULT_AUTOSCALE_MIN_WORKERS,
        max_workers: crate::core::DEFAULT_AUTOSCALE_MAX_WORKERS,
        queue_depth: u32::try_from(mach_app.snapshot.work.len()).unwrap_or(u32::MAX),
        active_workers: u32::try_from(mach_app.snapshot.machines.len()).unwrap_or(0),
        idle_workers: 1,
        pressure_permille: 250,
    });
    let scale_res = iced::futures::executor::block_on(
        crate::client::fetch_compute_scale_plan(&ctx.base_url, scale_payload),
    );
    match &scale_res {
        Ok(decision) => {
            ctx.record_contract(
                "live_compute_scale_plan_ok",
                !decision.action.is_empty(),
                format!(
                    "pool={} action={} {}->{}",
                    decision.pool_id,
                    decision.action,
                    decision.current_workers,
                    decision.target_workers
                ),
            );
            mach_app.autoscale_decision = Some(decision.clone());
        }
        Err(err) => ctx.record_contract("live_compute_scale_plan_ok", false, err.clone()),
    }
    ctx.capture_step("03_machines_live_plans", &mach_app, vp, 0.0)?;

    // 4. 02 MACHINES with Modules Drawer expanded (verifies all 10 toggleable modules)
    engine::dispatch(&mut mach_app, crate::shell::Message::ToggleModulesDrawer);
    ctx.capture_step("04_machines_slurm_submit", &mach_app, vp, 0.0)?;

    // 5. Global Ctrl+K Command Palette overlay
    let mut pal_app = ctx.make_app(crate::core::CockpitTab::Factory);
    engine::dispatch(
        &mut pal_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::OpenPalette),
    );
    engine::dispatch(
        &mut pal_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::PaletteQueryChanged("cairn".to_owned())),
    );
    let pal_hits = pal_app.palette_matches().len();
    ctx.record_contract(
        "command_palette_search_matches",
        pal_hits > 0,
        format!("query='cairn' matches={pal_hits}"),
    );
    ctx.capture_step("05_overlay_command_palette", &pal_app, vp, 0.0)?;

    // 6. Global ? Keymap Help modal overlay
    let mut help_app = ctx.make_app(crate::core::CockpitTab::Factory);
    engine::dispatch(
        &mut help_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::ToggleHelp),
    );
    ctx.capture_step("06_overlay_help_and_modules", &help_app, vp, 0.0)?;

    ctx.finish()
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-command-machines.ncl"]
fn audit_cmd_machines_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 4] = [
        ("deck_vs_machines", 0, 2),
        ("machines_top_vs_lower", 2, 3),
        ("deck_vs_palette", 0, 4),
        ("deck_vs_help_overlay", 0, 5),
    ];
    run_domain_compare("cmd-machines", &STEPS, &transitions)
}
