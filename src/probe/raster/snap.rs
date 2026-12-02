//! Live-server visual audit test (`#[ignore]`) capturing PNG screenshots across all views.

const MAX_LIVE_AUDIT_VIOLATIONS: usize = 8_192;

pub(super) struct LiveAuditCtx {
    pub(super) base_url: &'static str,
    pub(super) out_dir: std::path::PathBuf,
    pub(super) snapshot: crate::core::CockpitSnapshot,
    pub(super) dense_fallback: crate::core::CockpitSnapshot,
    pub(super) live_cairn_detail:
        Option<(String, String, bool, crate::core::CairnChangeDetailView)>,
    pub(super) live_archived: Vec<crate::core::CairnChangeSummaryView>,
    pub(super) tags: super::super::engine::model::WidgetTags,
    pub(super) violations: Vec<super::super::engine::model::Violation>,
}

impl LiveAuditCtx {
    pub(super) fn make_live_app(
        &self,
        tab: crate::core::CockpitTab,
        is_dark: bool,
    ) -> crate::shell::CockpitApp {
        let mut modules = crate::core::CockpitModuleConfig::default();
        modules.enable(crate::core::CockpitTab::Egglog);
        let (mut app, _) = crate::shell::CockpitApp::new(self.base_url.to_owned(), modules, tab);
        app.loading = false;
        app.dark_mode = is_dark;
        app.snapshot = self.snapshot.clone();
        app.last_watch_rv = app.snapshot.head_rv;
        app.gauges.set_targets(&app.snapshot.machines);
        app.egglog_editor = Some(iced::widget::text_editor::Content::with_text(
            crate::core::SAMPLE_EGGLOG_WORKFLOW,
        ));
        super::super::engine::dispatch(&mut app, crate::shell::Message::Noop);
        app
    }

    pub(super) fn record_view(
        &mut self,
        app: &crate::shell::CockpitApp,
        viewport: iced::Size,
        ctx_label: &str,
    ) {
        let found =
            super::super::engine::verify::inspect_app_view(app, viewport, &self.tags, ctx_label);
        for v in found {
            if self.violations.len() < MAX_LIVE_AUDIT_VIOLATIONS {
                self.violations.push(v);
            }
        }
    }
}

#[test]
#[ignore = "live-data visual audit against http://127.0.0.1:8095; run with --ignored --nocapture"]
fn capture_live_audit_screenshots() -> Result<(), String> {
    let out_dir_str =
        std::env::var("KILN_GUI_AUDIT_DIR").unwrap_or_else(|_| "/tmp/kiln-gui-audit".to_owned());
    let out_dir = std::path::PathBuf::from(&out_dir_str);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("create audit dir {}: {e}", out_dir.display()))?;
    let mut ctx = build_live_audit_ctx(out_dir)?;
    run_narrow_audit_pass(&mut ctx)?;
    for &is_dark in &[true, false] {
        super::reel::run_lower_half_pass(&mut ctx, is_dark)?;
    }
    println!(
        "LIVE INVARIANT REPORT ({} total violations):\n{}",
        ctx.violations.len(),
        super::super::engine::geom::format_violations_report(&ctx.violations)
    );
    if !ctx.violations.is_empty() {
        return Err(super::super::engine::geom::format_violations_report(
            &ctx.violations,
        ));
    }
    Ok(())
}

fn build_live_audit_ctx(out_dir: std::path::PathBuf) -> Result<LiveAuditCtx, String> {
    let base_url = "http://127.0.0.1:8095";
    let snapshot = iced::futures::executor::block_on(
        crate::client::fetch_snapshot_for_connection(base_url, crate::core::HC_ALL_CONNECTION_ID),
    );
    print_live_snapshot_summary(&snapshot);
    let live_cairn_detail = snapshot
        .cairn_changes
        .iter()
        .find(|chg| !chg.archived)
        .or_else(|| snapshot.cairn_changes.first())
        .and_then(|chg| {
            iced::futures::executor::block_on(crate::client::fetch_cairn_detail(
                base_url,
                &chg.repository,
                &chg.change_id,
                chg.archived,
            ))
            .ok()
            .map(|detail| {
                (
                    chg.repository.clone(),
                    chg.change_id.clone(),
                    chg.archived,
                    detail,
                )
            })
        });
    let live_archived =
        iced::futures::executor::block_on(crate::client::fetch_archived_cairn_changes(base_url))
            .unwrap_or_else(|_| Vec::new());
    let dense_fallback = super::super::seed::dense_cockpit_snapshot()?;
    println!(
        "LIVE EXTRA: tokens={} approvals={} mq_queue={} live_archived={}",
        snapshot.tokens.len(),
        snapshot.approvals.len(),
        snapshot.merge_train.as_ref().map_or(0, |mt| mt.queue.len()),
        live_archived.len(),
    );
    Ok(LiveAuditCtx {
        base_url,
        out_dir,
        snapshot,
        dense_fallback,
        live_cairn_detail,
        live_archived,
        tags: super::super::engine::model::WidgetTags::detect(),
        violations: Vec::with_capacity(64),
    })
}

fn print_live_snapshot_summary(snapshot: &crate::core::CockpitSnapshot) {
    let fairness_tenants = snapshot.fairness.as_ref().map_or(0, |f| f.tenants.len());
    let slurm_parts = snapshot
        .slurm_status
        .as_ref()
        .map_or(0, |s| s.partitions.len());
    let slurm_jobs = snapshot.slurm_status.as_ref().map_or(0, |s| s.jobs.len());
    println!(
        "LIVE SNAPSHOT: machines={} claims={} work={} fairness_tenants={} projects={} cairn_changes={} panes={} attempts={} slurm_parts={} slurm_jobs={} merge_train={} error={:?}",
        snapshot.machines.len(),
        snapshot.claims.len(),
        snapshot.work.len(),
        fairness_tenants,
        snapshot.projects.len(),
        snapshot.cairn_changes.len(),
        snapshot.panes.len(),
        snapshot.attempts.len(),
        slurm_parts,
        slurm_jobs,
        snapshot.merge_train.is_some(),
        snapshot.error,
    );
}

fn run_narrow_audit_pass(ctx: &mut LiveAuditCtx) -> Result<(), String> {
    let all_tabs = [
        crate::core::CockpitTab::Machines,
        crate::core::CockpitTab::Claims,
        crate::core::CockpitTab::Work,
        crate::core::CockpitTab::MergeQueue,
        crate::core::CockpitTab::Panes,
        crate::core::CockpitTab::Cairn,
        crate::core::CockpitTab::Editor,
        crate::core::CockpitTab::Egglog,
    ];
    let narrow_vp = iced::Size::new(800.0, 600.0);
    for &tab in &all_tabs {
        for &is_dark in &[true, false] {
            let app = ctx.make_live_app(tab, is_dark);
            let theme_name = if is_dark { "dark" } else { "paper" };
            let label = format!("p1-narrow tab={} 800x600 theme={theme_name}", tab.as_str());
            ctx.record_view(&app, narrow_vp, &label);
            super::deck::render_app_to_png(
                &app,
                narrow_vp,
                &ctx.out_dir.join(format!(
                    "p1_narrow_800x600_{}_{theme_name}.png",
                    tab.as_str()
                )),
            )?;
        }
    }
    Ok(())
}
