//! Domain 5 headless UI + live-contract audit:
//! `09 VISUAL EDITOR` (Lattice domain + Nickel export, Cairn live-project domain + traceability),
//! and `10 EGGLOG` (workflow equivalence verifier offline + output rendering).

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const STEPS: [&str; 6] = [
    "01_editor_lattice_graph",
    "02_editor_lattice_nickel",
    "03_editor_cairn_graph",
    "04_editor_cairn_diagnostics",
    "05_egglog_default_editor",
    "06_egglog_verified_output",
];

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-editor-egglog.ncl"]
fn audit_editor_egglog_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env("editor-egglog")?;
    let vp = iced::Size::new(1440.0, 960.0);

    // 1. 09 VISUAL EDITOR — Lattice nodegraph default
    let mut ed_app = ctx.make_app(crate::core::CockpitTab::Editor);
    engine::dispatch(
        &mut ed_app,
        crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Lattice),
    );
    let nickel_preview = ed_app.graph_editor.render_export_preview();
    ctx.record_contract(
        "editor_lattice_nickel_export_ok",
        !nickel_preview.trim().is_empty(),
        format!("export_bytes={}", nickel_preview.len()),
    );
    ctx.capture_step("01_editor_lattice_graph", &ed_app, vp, 0.0)?;

    // 2. 09 VISUAL EDITOR — Nickel export preview tab
    ed_app.editor_import_open = true;
    ed_app.editor_import_draft = nickel_preview;
    ctx.capture_step("02_editor_lattice_nickel", &ed_app, vp, 0.0)?;

    // 3. 09 VISUAL EDITOR — Cairn domain loaded from live `onixresearch/kiln`
    let mut cairn_ed = ctx.make_app(crate::core::CockpitTab::Editor);
    engine::dispatch(
        &mut cairn_ed,
        crate::shell::Message::EditorSwitchDomain(crate::blueprint::EditorDomain::Cairn),
    );
    engine::dispatch(
        &mut cairn_ed,
        crate::shell::Message::EditorLoadCairnProject("onixresearch/kiln".to_owned()),
    );
    let cairn_export = cairn_ed.graph_editor.render_export_preview();
    ctx.record_contract(
        "editor_cairn_live_project_load_ok",
        !cairn_export.trim().is_empty() && cairn_ed.graph_editor.last_error.is_none(),
        format!(
            "repo=onixresearch/kiln export_bytes={} last_error={:?}",
            cairn_export.len(),
            cairn_ed.graph_editor.last_error
        ),
    );
    ctx.capture_step("03_editor_cairn_graph", &cairn_ed, vp, 0.0)?;

    // 4. 09 VISUAL EDITOR — Cairn diagnostics scrolled / lower panel
    ctx.capture_step("04_editor_cairn_diagnostics", &cairn_ed, vp, 1.0)?;

    // 5. 10 EGGLOG — default editor
    let mut egg_app = ctx.make_app(crate::core::CockpitTab::Egglog);
    egg_app.egglog_editor = Some(iced::widget::text_editor::Content::with_text(
        crate::core::SAMPLE_EGGLOG_WORKFLOW,
    ));
    ctx.capture_step("05_egglog_default_editor", &egg_app, vp, 0.0)?;

    // 6. 10 EGGLOG — run offline verifier + check output
    engine::dispatch(&mut egg_app, crate::shell::Message::RunEgglogOffline);
    let egg_ok = egg_app
        .egglog_output
        .as_deref()
        .is_some_and(|out| !out.trim().is_empty());
    ctx.record_contract(
        "egglog_offline_verifier_ok",
        egg_ok,
        format!(
            "output_len={}",
            egg_app.egglog_output.as_deref().map_or(0, str::len)
        ),
    );
    ctx.capture_step("06_egglog_verified_output", &egg_app, vp, 0.0)?;

    ctx.finish()
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-editor-egglog.ncl"]
fn audit_editor_egglog_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 4] = [
        ("editor_lattice_vs_import_modal", 0, 1),
        ("editor_lattice_vs_cairn", 0, 2),
        ("editor_vs_egglog", 0, 4),
        ("egglog_before_vs_verified", 4, 5),
    ];
    run_domain_compare("editor-egglog", &STEPS, &transitions)
}
