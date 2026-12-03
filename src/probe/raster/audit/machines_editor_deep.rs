//! Domain 8 headless UI + live-contract audit:
//! `02 MACHINES` Finalizers/Policy/OIDC & Slurm Submit, `09 VISUAL EDITOR` T->B layout,
//! Diagnostics, Cairn JSON export & Undo/Redo, `06 MERGE QUEUE` filtered overlap inspector,
//! and `10 EGGLOG` **live remote proof** against `https://kiln.blr.dev/api/verify/egglog`.

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const STEPS: [&str; 6] = [
    "01_machines_finalizers_policy",
    "02_machines_slurm_cluster_submit",
    "03_editor_tb_layout_diagnostics",
    "04_editor_cairn_starter_json",
    "05_mq_filtered_overlap_probe",
    "06_egglog_live_remote_proof",
];

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-machines-editor-deep.ncl"]
fn audit_machines_editor_deep_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env("machines-editor-deep")?;
    let vp = iced::Size::new(1440.0, 960.0);

    // 1. 02 MACHINES — Finalizers Force-Clear + Live Policy + OIDC
    let mut fin_app = ctx.make_app(crate::core::CockpitTab::Machines);
    if fin_app.snapshot.finalizers.is_empty() {
        fin_app.snapshot.finalizers = ctx.dense_fallback.finalizers.clone();
        fin_app.snapshot.finalizer_pending_keys = ctx.dense_fallback.finalizer_pending_keys.clone();
    }
    fin_app.live_policy = Some(crate::core::LivePolicyView {
        generation: 42,
        autonomous_reconcile: true,
        auto_remediate: true,
        machine_slot_overrides: std::collections::BTreeMap::from([
            ("aspen3".to_owned(), 4),
            ("britton-desktop".to_owned(), 6),
        ]),
    });
    fin_app.finalizer_reason = "operator-confirmed orphaned worktree cleanup".to_owned();
    let fin_witness_ok = fin_app.snapshot.finalizers.first().is_some_and(|fin| {
        let auth = fin_app.caller_auth_context();
        let clearable = crate::core::finalizer_clearable_keys(
            fin,
            &fin_app.snapshot.finalizer_pending_keys,
        );
        let pending_refs: Vec<&str> = clearable.iter().map(String::as_str).collect();
        clearable.first().is_some_and(|key| {
            crate::core::prove_finalizer_force_clear(
                &auth,
                &kiln_fleet_core::action_witnesses::FinalizerForceClearInput {
                    attempt_id: &fin.attempt,
                    phase: &fin.phase,
                    pending: &pending_refs,
                    key,
                    reason: &fin_app.finalizer_reason,
                },
            )
            .is_ok()
        })
    });
    ctx.record_contract(
        "machines_finalizer_witness_ok",
        fin_witness_ok,
        format!(
            "finalizers={} witness_ok={fin_witness_ok}",
            fin_app.snapshot.finalizers.len()
        ),
    );
    ctx.capture_step("01_machines_finalizers_policy", &fin_app, vp, 1.0)?;

    // 2. 02 MACHINES — Slurm Cluster Monitor + Batch Submit Form
    let mut slurm_mach = ctx.make_app(crate::core::CockpitTab::Machines);
    slurm_mach.slurm_submit_form.partition = "batch".to_owned();
    slurm_mach.slurm_submit_form.cpus = "4".to_owned();
    slurm_mach.slurm_submit_form.command = "echo kiln-audit-ok".to_owned();
    ctx.capture_step("02_machines_slurm_cluster_submit", &slurm_mach, vp, 0.65)?;

    // 3. 09 VISUAL EDITOR — DIR: T->B Top-to-Bottom layout + Diagnostics (disconnected/empty node)
    let mut ed_diag = ctx.make_app(crate::core::CockpitTab::Editor);
    engine::dispatch(
        &mut ed_diag,
        crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Lattice),
    );
    engine::dispatch(&mut ed_diag, crate::shell::Message::EditorToggleLayoutDirection);
    engine::dispatch(
        &mut ed_diag,
        crate::shell::Message::EditorAddNode(crate::blueprint::EditorNodeKind::Lattice(
            crate::blueprint::LatticeNodeKind::Test,
        )),
    );
    engine::dispatch(
        &mut ed_diag,
        crate::shell::Message::EditorSelectedDetailChanged(String::new()),
    );
    let diag_count = ed_diag.graph_editor.validate().len();
    engine::dispatch(&mut ed_diag, crate::shell::Message::EditorUndo);
    let undo_ok = ed_diag.graph_editor.can_redo();
    engine::dispatch(&mut ed_diag, crate::shell::Message::EditorRedo);
    ctx.record_contract(
        "editor_diagnostics_and_undo_redo_ok",
        diag_count > 0 && undo_ok,
        format!("diagnostics={diag_count} undo_redo_ok={undo_ok}"),
    );
    ctx.capture_step("03_editor_tb_layout_diagnostics", &ed_diag, vp, 0.0)?;

    // 4. 09 VISUAL EDITOR — Cairn Starter Template (8 nodes) + JSON export
    let mut ed_cairn = ctx.make_app(crate::core::CockpitTab::Editor);
    engine::dispatch(
        &mut ed_cairn,
        crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Cairn),
    );
    ed_cairn.graph_editor.export_format = crate::blueprint::ExportFormat::Json;
    let json_export = ed_cairn.graph_editor.render_export_preview();
    let json_valid = serde_json::from_str::<serde_json::Value>(&json_export).is_ok();
    ctx.record_contract(
        "editor_cairn_json_export_valid",
        json_valid,
        format!("bytes={} valid_json={json_valid}", json_export.len()),
    );
    ctx.capture_step("04_editor_cairn_starter_json", &ed_cairn, vp, 0.0)?;

    // 5. 06 MERGE QUEUE — Filtered (`SKIPPED`) + bottom PR Inspector & Touched-Path Overlap + Audit Feed
    let mut mq_probe = ctx.make_app(crate::core::CockpitTab::MergeQueue);
    mq_probe.snapshot.merge_train = ctx.dense_fallback.merge_train.clone();
    mq_probe.mq_filter = crate::core::MergeQueueFilter::Skipped;
    mq_probe.mq_selected_pr = Some(706);
    engine::dispatch(&mut mq_probe, crate::shell::Message::Noop);
    ctx.capture_step("05_mq_filtered_overlap_probe", &mq_probe, vp, 1.0)?;

    // 6. 10 EGGLOG — Live Remote Proof via `https://kiln.blr.dev/api/verify/egglog`
    let remote_url = std::env::var("KILN_UI_REMOTE_URL")
        .unwrap_or_else(|_| crate::core::DEFAULT_REMOTE_URL.to_owned());
    let mut egg_remote = ctx.make_app(crate::core::CockpitTab::Egglog);
    egg_remote.url = remote_url.clone();
    egg_remote.egglog_editor = Some(iced::widget::text_editor::Content::with_text(
        crate::core::SAMPLE_EGGLOG_WORKFLOW,
    ));
    let proof_res = crate::core::prove_egglog_remote_proof(
        &remote_url,
        crate::core::SAMPLE_EGGLOG_WORKFLOW,
        false,
    );
    match proof_res {
        Ok(proof) => {
            let live_res = iced::futures::executor::block_on(crate::client::verify_egglog(
                &remote_url,
                &proof,
            ));
            match live_res {
                Ok(receipt) => {
                    let is_ok = receipt.contains("equivalent") || receipt.contains("verified");
                    ctx.record_contract(
                        "live_remote_egglog_verify_ok",
                        is_ok,
                        format!("url={remote_url}/api/verify/egglog bytes={}", receipt.len()),
                    );
                    egg_remote.egglog_output = Some(receipt);
                }
                Err(err) => {
                    ctx.record_contract(
                        "live_remote_egglog_verify_ok",
                        false,
                        format!("url={remote_url}/api/verify/egglog err={err}"),
                    );
                    egg_remote.egglog_output = Some(format!("REMOTE VERIFY FAILED: {err}"));
                }
            }
        }
        Err(block) => {
            ctx.record_contract(
                "live_remote_egglog_verify_ok",
                false,
                format!("proof blocked: {}", block.reason()),
            );
        }
    }
    ctx.capture_step("06_egglog_live_remote_proof", &egg_remote, vp, 0.0)?;

    ctx.finish()
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-machines-editor-deep.ncl"]
fn audit_machines_editor_deep_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 4] = [
        ("machines_finalizers_vs_slurm", 0, 1),
        ("editor_tb_vs_cairn_json", 2, 3),
        ("mq_probe_vs_egglog_remote", 4, 5),
        ("machines_vs_editor_tb", 0, 2),
    ];
    run_domain_compare("machines-editor-deep", &STEPS, &transitions)
}
