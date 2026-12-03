//! Domain 7 headless UI + live-contract audit:
//! Secondary forms, drawers, tabs, and specialized viewers across Cairn, Projects,
//! Work Approvals/Inspector, and Live Panes Unified Diff (`TERMINAL | DIFF`).

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const STEPS: [&str; 6] = [
    "01_cairn_new_change_form",
    "02_cairn_projects_enroll",
    "03_cairn_inspector_tasks_promote",
    "04_cairn_archived_lazy_tab",
    "05_work_approvals_and_inspector",
    "06_panes_unified_diff_viewer",
];

const SAMPLE_UNIFIED_DIFF: &str = "\
diff --git a/src/views/widgets/layer.rs b/src/views/widgets/layer.rs\r\n\
index 1122334..5566778 100644\r\n\
--- a/src/views/widgets/layer.rs\r\n\
+++ b/src/views/widgets/layer.rs\r\n\
@@ -156,7 +156,11 @@ impl Widget for ClippedCanvas {\r\n\
-        _viewport: &iced::Rectangle,\r\n\
+        viewport: &iced::Rectangle,\r\n\
     ) {\r\n\
         let bounds = layout.bounds();\r\n\
+        let Some(visible_bounds) = bounds.intersection(viewport) else {\r\n\
+            return;\r\n\
+        };\r\n";

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-forms-diffs-projects.ncl"]
fn audit_forms_diffs_projects_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env("forms-diffs-projects")?;
    let vp = iced::Size::new(1440.0, 960.0);

    // 1. 08 CAIRN — `+ NEW CAIRN CHANGE` scaffold form (positive enrolled + negative unenrolled)
    let mut create_app = ctx.make_app(crate::core::CockpitTab::Cairn);
    create_app.cairn_show_create_form = true;
    create_app.cairn_create_form.repository = "onixresearch/not-enrolled-repo".to_owned();
    create_app.cairn_create_form.change_id = "audit-ui-invariants".to_owned();
    create_app.cairn_create_form.domain = "cockpit".to_owned();
    create_app.cairn_create_form.request =
        "Verify every UI component and enforce compile-time layout invariants.".to_owned();
    let unenrolled_rejected = create_app.prove_cairn_create_form().is_err();
    let enrolled_repo = create_app
        .snapshot
        .projects
        .iter()
        .find(|p| p.checkout.is_some())
        .map_or_else(|| "onixresearch/kiln".to_owned(), |p| p.repository.clone());
    create_app.cairn_create_form.repository = enrolled_repo.clone();
    let create_valid = create_app.prove_cairn_create_form().is_ok();
    ctx.record_contract(
        "cairn_create_form_validation_ok",
        create_valid && unenrolled_rejected,
        format!(
            "enrolled_repo={enrolled_repo} valid={create_valid} unenrolled_rejected={unenrolled_rejected}"
        ),
    );
    ctx.capture_step("01_cairn_new_change_form", &create_app, vp, 0.0)?;

    // 2. 08 CAIRN — Dynamic Projects Ledger + `+ ENROLL PROJECT` drawer
    let mut proj_app = ctx.make_app(crate::core::CockpitTab::Cairn);
    let projects_count = proj_app.snapshot.projects.len();
    ctx.record_contract(
        "live_projects_endpoint_ok",
        projects_count > 0,
        format!("projects_loaded={projects_count}"),
    );
    proj_app.project_show_enroll_form = true;
    proj_app.project_enroll_form.repository = "onixresearch/lattice".to_owned();
    proj_app.project_enroll_form.project = "lattice".to_owned();
    proj_app.project_enroll_form.checkout = "/home/brittonr/git/OnixResearch/lattice".to_owned();
    ctx.capture_step("02_cairn_projects_enroll", &proj_app, vp, 1.0)?;

    // 3. 08 CAIRN — Inspector TASKS.MD tab + Validation Gates + Promote Form + Dependencies
    let mut tasks_app = ctx.make_app(crate::core::CockpitTab::Cairn);
    super::super::super::seed::attach_cairn_inspector(&mut tasks_app);
    tasks_app.cairn_artifact_tab = crate::core::CairnArtifactTab::Tasks;
    tasks_app.cairn_artifact_editor = iced::widget::text_editor::Content::with_text(
        "- [x] Build headless audit\n- [ ] Verify every drawer and modal",
    );
    tasks_app.cairn_repo_filter = Some("onixresearch/kiln".to_owned());
    ctx.capture_step("03_cairn_inspector_tasks_promote", &tasks_app, vp, 0.65)?;

    // 4. 08 CAIRN — Lazy-loaded `ARCHIVED (LOAD)` tab via live `/v1/cairn/changes?include_archived=true`
    let mut arch_app = ctx.make_app(crate::core::CockpitTab::Cairn);
    let ep_gen = arch_app.endpoint_gen;
    let arch_res = iced::futures::executor::block_on(crate::client::fetch_archived_cairn_changes(
        &ctx.base_url,
    ));
    match &arch_res {
        Ok(list) => {
            ctx.record_contract(
                "live_archived_cairns_fetch_ok",
                !list.is_empty(),
                format!("archived_changes={}", list.len()),
            );
        }
        Err(err) => {
            ctx.record_contract("live_archived_cairns_fetch_ok", false, err.clone());
        }
    }
    engine::dispatch(
        &mut arch_app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Archived),
    );
    engine::dispatch(
        &mut arch_app,
        crate::shell::Message::CairnArchivedLoaded(ep_gen, arch_res),
    );
    ctx.capture_step("04_cairn_archived_lazy_tab", &arch_app, vp, 0.0)?;

    // 5. 05 WORK QUEUE — PR Contributor Approvals Queue + Expanded Work Item Inspector
    let mut work_app = ctx.make_app(crate::core::CockpitTab::Work);
    if work_app.snapshot.approvals.is_empty() {
        work_app.snapshot.approvals = ctx.dense_fallback.approvals.clone();
    }
    if work_app.snapshot.work.is_empty() {
        work_app.snapshot.work = ctx.dense_fallback.work.clone();
        work_app.snapshot.work_meta = ctx.dense_fallback.work_meta.clone();
    }
    work_app.work_inspected_key = work_app
        .snapshot
        .work
        .first()
        .map(|w| crate::core::work_meta_key(&w.repository, &w.title));
    engine::dispatch(&mut work_app, crate::shell::Message::Noop);
    ctx.capture_step("05_work_approvals_and_inspector", &work_app, vp, 0.0)?;

    // 6. 07 LIVE PANES — Unified Diff Viewer (`TERMINAL | DIFF`) + Unlinked Attempts
    let mut diff_app = ctx.make_app(crate::core::CockpitTab::Panes);
    if diff_app.snapshot.attempts.is_empty() {
        diff_app.snapshot.attempts = ctx.dense_fallback.attempts.clone();
    }
    let session =
        crate::tty::HcRioSession::new_headless_http_snapshot(&crate::tty::HeadlessSnapshotSpec {
            machine: "britton-desktop",
            pane_id: "pane-diff-01",
            connection_id: "local",
            cols: 120,
            rows: 30,
            sample_output: SAMPLE_UNIFIED_DIFF,
        })?;
    let parsed_diff = crate::core::upgrade::parse_unified_diff(SAMPLE_UNIFIED_DIFF, None);
    ctx.record_contract(
        "panes_unified_diff_parsed_ok",
        !parsed_diff.files.is_empty(),
        format!("files={}", parsed_diff.files.len()),
    );
    diff_app.rio_session = Some(session);
    engine::dispatch(
        &mut diff_app,
        crate::shell::Message::Ui(crate::shell::UiMsg::TogglePaneDiff),
    );
    ctx.capture_step("06_panes_unified_diff_viewer", &diff_app, vp, 0.8)?;

    ctx.finish()
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-forms-diffs-projects.ncl"]
fn audit_forms_diffs_projects_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 4] = [
        ("cairn_create_vs_projects_enroll", 0, 1),
        ("cairn_tasks_vs_archived_tab", 2, 3),
        ("work_approvals_vs_panes_diff", 4, 5),
        ("cairn_create_vs_tasks_inspector", 0, 2),
    ];
    run_domain_compare("forms-diffs-projects", &STEPS, &transitions)
}
