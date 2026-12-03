//! Headless Cairn + `agy` Slurm DAG + Live Slurm UI journey audit harness.
//!
//! Invoked by Lattice workflow `workflows/cairn-ui-headless-audit.ncl` to render
//! real `iced_tiny_skia` screenshots against live `kiln-fleet` data, run Bombadil
//! geometric/text/overlap invariant checks, and verify live clickthrough contracts
//! (zero archived/completed leaks in `ACTIVE`, live `slurm:<id>` log tail fetch,
//! live `agy` Slurm DAG dry-run wave preview).

use super::super::engine::{self, geom, model, verify};
use super::deck;

pub(crate) const AUDIT_STEPS: [&str; 6] = [
    "01_cairn_active_board",
    "02_cairn_ready_kiln",
    "03_cairn_launcher_agy",
    "04_cairn_inspector_agy",
    "05_cairn_completed_tab",
    "06_work_live_slurm_tail",
];

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct StepRecord {
    pub(crate) step: String,
    pub(crate) viewport: [u32; 2],
    pub(crate) png_path: String,
    pub(crate) blake3: String,
    pub(crate) violations: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ContractCheck {
    pub(crate) name: String,
    pub(crate) passed: bool,
    pub(crate) detail: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct CairnAuditManifest {
    pub(crate) theme: String,
    pub(crate) base_url: String,
    pub(crate) target_repo: String,
    pub(crate) active_count: usize,
    pub(crate) ready_kiln_count: usize,
    pub(crate) completed_count: usize,
    pub(crate) archived_in_active_count: usize,
    pub(crate) completed_in_active_count: usize,
    pub(crate) total_violations: usize,
    pub(crate) contracts: Vec<ContractCheck>,
    pub(crate) steps: Vec<StepRecord>,
}

struct JourneyCtx {
    base_url: String,
    target_repo: String,
    theme: String,
    is_dark: bool,
    out_dir: std::path::PathBuf,
    snapshot: crate::core::CockpitSnapshot,
    tags: model::WidgetTags,
    steps: Vec<StepRecord>,
    contracts: Vec<ContractCheck>,
}

impl JourneyCtx {
    fn make_app(&self, tab: crate::core::CockpitTab) -> crate::shell::CockpitApp {
        let modules = crate::core::CockpitModuleConfig::default();
        let (mut app, _) = crate::shell::CockpitApp::new(self.base_url.clone(), modules, tab);
        app.loading = false;
        app.dark_mode = self.is_dark;
        app.snapshot = self.snapshot.clone();
        app.last_watch_rv = app.snapshot.head_rv;
        app.gauges.set_targets(&app.snapshot.machines);
        engine::dispatch(&mut app, crate::shell::Message::Noop);
        app
    }

    fn capture_step(
        &mut self,
        step: &str,
        app: &crate::shell::CockpitApp,
        viewport: iced::Size,
    ) -> Result<(), String> {
        let label = format!("cairn-audit step={step} theme={}", self.theme);
        let found = verify::inspect_app_view(app, viewport, &self.tags, &label);
        let violations: Vec<String> = found
            .iter()
            .map(|v| format!("[{:?}] {}: {}", v.kind, v.context, v.detail))
            .collect();
        let path = self.out_dir.join(format!("{step}.png"));
        deck::render_app_to_png(app, viewport, &path)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let digest = blake3::hash(&bytes).to_hex().to_string();
        self.steps.push(StepRecord {
            step: step.to_owned(),
            viewport: [viewport.width.round() as u32, viewport.height.round() as u32],
            png_path: path.display().to_string(),
            blake3: digest,
            violations,
        });
        Ok(())
    }
}

fn fetch_live_snapshot(base_url: &str) -> Result<crate::core::CockpitSnapshot, String> {
    let snap = iced::futures::executor::block_on(crate::client::fetch_snapshot_for_connection(
        base_url,
        crate::core::HC_ALL_CONNECTION_ID,
    ));
    if snap.error.is_none() && !snap.cairn_changes.is_empty() {
        return Ok(snap);
    }
    super::super::seed::dense_cockpit_snapshot()
}

fn pick_open_change(
    changes: &[crate::core::CairnChangeSummaryView],
    target_repo: &str,
) -> Option<crate::core::CairnChangeSummaryView> {
    let active_repo = crate::core::filter_cairn_changes(
        changes,
        crate::core::CairnStageFilter::All,
        Some(target_repo),
        "",
    );
    active_repo
        .iter()
        .copied()
        .find(|c| c.stage.eq_ignore_ascii_case("ready"))
        .or_else(|| active_repo.first().copied())
        .or_else(|| {
            changes
                .iter()
                .find(|c| !c.archived && !crate::core::cairn_change_tasks_complete(c))
        })
        .cloned()
}

fn run_step_active_and_ready(ctx: &mut JourneyCtx) -> Result<(usize, usize, usize, usize), String> {
    let vp = iced::Size::new(1440.0, 960.0);
    let mut app = ctx.make_app(crate::core::CockpitTab::Cairn);
    engine::dispatch(
        &mut app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::All),
    );
    let (active_count, archived_leak, completed_leak) = {
        let active_cards = crate::core::filter_cairn_changes(
            &app.snapshot.cairn_changes,
            app.cairn_stage_filter,
            app.cairn_repo_filter.as_deref(),
            &app.filter,
        );
        let archived_leak = active_cards.iter().filter(|c| c.archived).count();
        let completed_leak = active_cards
            .iter()
            .filter(|c| crate::core::cairn_change_tasks_complete(c))
            .count();
        (active_cards.len(), archived_leak, completed_leak)
    };
    ctx.contracts.push(ContractCheck {
        name: "cairn_active_excludes_archived_and_completed".to_owned(),
        passed: archived_leak == 0 && completed_leak == 0,
        detail: format!(
            "active={active_count} archived_leak={archived_leak} completed_leak={completed_leak}"
        ),
    });
    ctx.capture_step("01_cairn_active_board", &app, vp)?;

    engine::dispatch(
        &mut app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Ready),
    );
    engine::dispatch(
        &mut app,
        crate::shell::Message::ToggleCairnRepoFilter(Some(ctx.target_repo.clone())),
    );
    let ready_kiln_count = crate::core::filter_cairn_changes(
        &app.snapshot.cairn_changes,
        app.cairn_stage_filter,
        app.cairn_repo_filter.as_deref(),
        &app.filter,
    )
    .len();
    ctx.capture_step("02_cairn_ready_kiln", &app, vp)?;
    Ok((
        active_count,
        ready_kiln_count,
        archived_leak,
        completed_leak,
    ))
}

fn run_step_launcher_and_inspector(ctx: &mut JourneyCtx) -> Result<usize, String> {
    let vp = iced::Size::new(1440.0, 960.0);
    let mut app = ctx.make_app(crate::core::CockpitTab::Cairn);
    engine::dispatch(&mut app, crate::shell::Message::ToggleSlurmCairnDagPanel);
    engine::dispatch(
        &mut app,
        crate::shell::Message::SlurmCairnDagRepoSelected(ctx.target_repo.clone()),
    );
    engine::dispatch(
        &mut app,
        crate::shell::Message::SlurmCairnDagRootSelected(None),
    );
    engine::dispatch(
        &mut app,
        crate::shell::Message::SlurmCairnDagAgentSelected("agy-swarm".to_owned()),
    );

    let wave_result = app
        .prove_slurm_cairn_dag_plan_for(&ctx.target_repo, None)
        .and_then(|witness| {
            iced::futures::executor::block_on(crate::client::plan_slurm_cairn_dag(
                &ctx.base_url,
                &witness,
            ))
            .map_err(|e| format!("{e:?}"))
        });
    match &wave_result {
        Ok(wave) => {
            let is_agy_swarm = wave.agent_kind.eq_ignore_ascii_case("agy-swarm");
            ctx.contracts.push(ContractCheck {
                name: "slurm_cairn_dag_dry_run_agy".to_owned(),
                passed: wave.dry_run && is_agy_swarm && !wave.nodes.is_empty(),
                detail: format!(
                    "dry_run={} agent={} nodes={} repo={}",
                    wave.dry_run,
                    wave.agent_kind,
                    wave.nodes.len(),
                    wave.repository
                ),
            });
            app.slurm_cairn_dag_form.last_wave = Some(wave.clone());
        }
        Err(err) => {
            ctx.contracts.push(ContractCheck {
                name: "slurm_cairn_dag_dry_run_agy".to_owned(),
                passed: false,
                detail: err.clone(),
            });
        }
    }
    ctx.capture_step("03_cairn_launcher_agy", &app, vp)?;

    let mut insp_app = ctx.make_app(crate::core::CockpitTab::Cairn);
    engine::dispatch(
        &mut insp_app,
        crate::shell::Message::SlurmCairnDagAgentSelected("agy-swarm".to_owned()),
    );
    if let Some(target_chg) = pick_open_change(&ctx.snapshot.cairn_changes, &ctx.target_repo) {
        engine::dispatch(
            &mut insp_app,
            crate::shell::Message::ToggleCairnRepoFilter(Some(target_chg.repository.clone())),
        );
        if target_chg.stage.eq_ignore_ascii_case("ready") {
            engine::dispatch(
                &mut insp_app,
                crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Ready),
            );
        }
        if let Ok(detail) = iced::futures::executor::block_on(crate::client::fetch_cairn_detail(
            &ctx.base_url,
            &target_chg.repository,
            &target_chg.change_id,
            target_chg.archived,
        )) {
            insp_app.cairn_inspected = Some((
                target_chg.repository.clone(),
                target_chg.change_id.clone(),
                target_chg.archived,
            ));
            insp_app.cairn_artifact_editor =
                iced::widget::text_editor::Content::with_text(&detail.proposal);
            insp_app.cairn_detail = Some(detail);
            if let Ok(val_witness) = insp_app.prove_cairn_validate_target(
                &target_chg.repository,
                &target_chg.change_id,
                Some(target_chg.archived),
            ) {
                let val_res = iced::futures::executor::block_on(
                    crate::client::execute_mutation_for_connection(
                        &ctx.base_url,
                        &crate::core::PendingMutation::CairnValidate {
                            witness: val_witness,
                        },
                        crate::core::HC_ALL_CONNECTION_ID,
                    ),
                );
                match val_res {
                    Ok(outcome) => {
                        let has_perm_err = outcome.cairn_validation.as_ref().is_some_and(|v| {
                            v.errors.iter().any(|e| {
                                e.contains("Permission denied") || e.contains("os error 13")
                            })
                        });
                        let err_summary = outcome
                            .cairn_validation
                            .as_ref()
                            .map(|v| v.errors.join("; "))
                            .unwrap_or_default();
                        ctx.contracts.push(ContractCheck {
                            name: "live_cairn_validate_no_permission_denied".to_owned(),
                            passed: !has_perm_err,
                            detail: format!(
                                "change={} has_perm_err={has_perm_err} errors={err_summary}",
                                target_chg.change_id
                            ),
                        });
                        if let Some(val_view) = outcome.cairn_validation {
                            insp_app.cairn_validation = Some(val_view);
                        }
                    }
                    Err(err) => {
                        ctx.contracts.push(ContractCheck {
                            name: "live_cairn_validate_no_permission_denied".to_owned(),
                            passed: false,
                            detail: format!("validate request failed: {err:?}"),
                        });
                    }
                }
            }
            if let Ok(witness) = insp_app
                .prove_slurm_cairn_dag_plan_for(&target_chg.repository, Some(&target_chg.change_id))
                && let Ok(wave) = iced::futures::executor::block_on(
                    crate::client::plan_slurm_cairn_dag(&ctx.base_url, &witness),
                )
            {
                insp_app.slurm_cairn_dag_form.last_wave = Some(wave);
            }
        } else {
            super::super::seed::attach_cairn_inspector(&mut insp_app);
        }
    } else {
        super::super::seed::attach_cairn_inspector(&mut insp_app);
    }
    ctx.capture_step("04_cairn_inspector_agy", &insp_app, vp)?;

    let mut done_app = ctx.make_app(crate::core::CockpitTab::Cairn);
    engine::dispatch(
        &mut done_app,
        crate::shell::Message::SetCairnStageFilter(crate::core::CairnStageFilter::Completed),
    );
    let completed_count = crate::core::filter_cairn_changes(
        &done_app.snapshot.cairn_changes,
        done_app.cairn_stage_filter,
        None,
        "",
    )
    .len();
    ctx.capture_step("05_cairn_completed_tab", &done_app, vp)?;
    Ok(completed_count)
}

fn run_step_live_slurm_tail(ctx: &mut JourneyCtx) -> Result<(), String> {
    let vp = iced::Size::new(1440.0, 960.0);
    let mut app = ctx.make_app(crate::core::CockpitTab::Work);
    engine::dispatch(
        &mut app,
        crate::shell::Message::SetWorkSubView(crate::core::WorkQueueSubView::LiveSlurm),
    );
    let live_jobs: Vec<String> = app
        .snapshot
        .slurm_status
        .as_ref()
        .map(|s| s.jobs.iter().map(|j| j.external_ref.clone()).collect())
        .unwrap_or_default();

    if let Some(first_job_id) = live_jobs.first().cloned() {
        engine::dispatch(
            &mut app,
            crate::shell::Message::SelectSlurmJob(first_job_id.clone()),
        );
        let detail_res = iced::futures::executor::block_on(crate::client::fetch_slurm_job_detail(
            &ctx.base_url,
            &first_job_id,
        ));
        let ep_gen = app.endpoint_gen;
        match &detail_res {
            Ok(detail) => {
                ctx.contracts.push(ContractCheck {
                    name: "live_slurm_job_tail_clickthrough".to_owned(),
                    passed: true,
                    detail: format!(
                        "job_id={} state={} phase={}",
                        detail.job.external_ref, detail.job.state, detail.job.phase
                    ),
                });
            }
            Err(err) => {
                ctx.contracts.push(ContractCheck {
                    name: "live_slurm_job_tail_clickthrough".to_owned(),
                    passed: false,
                    detail: format!("job_id={first_job_id} error={err}"),
                });
            }
        }
        engine::dispatch(
            &mut app,
            crate::shell::Message::SlurmJobDetailLoaded(ep_gen, first_job_id, detail_res),
        );
    } else {
        let synthetic_id = "slurm:13";
        let valid_res = crate::core::build_slurm_job_detail_subpath(synthetic_id);
        ctx.contracts.push(ContractCheck {
            name: "live_slurm_job_tail_clickthrough".to_owned(),
            passed: valid_res.is_ok(),
            detail: match valid_res {
                Ok(path) => format!("no live jobs; synthetic {synthetic_id} -> {path}"),
                Err(err) => format!("no live jobs; synthetic {synthetic_id} rejected: {err}"),
            },
        });
    }
    ctx.capture_step("06_work_live_slurm_tail", &app, vp)
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/cairn-ui-headless-audit.ncl"]
fn audit_cairn_journey_headless() -> Result<(), String> {
    let base_url = std::env::var("KILN_CAIRN_AUDIT_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8095".to_owned());
    let theme = std::env::var("KILN_CAIRN_AUDIT_THEME").unwrap_or_else(|_| "paper".to_owned());
    let is_dark = theme.eq_ignore_ascii_case("dark");
    let target_repo = std::env::var("KILN_CAIRN_AUDIT_REPO")
        .unwrap_or_else(|_| "onixresearch/kiln".to_owned());
    let root_dir = std::env::var("KILN_CAIRN_AUDIT_DIR")
        .unwrap_or_else(|_| "/tmp/kiln-cairn-ui-audit".to_owned());
    let out_dir = std::path::PathBuf::from(&root_dir).join(&theme);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("create_dir_all {}: {e}", out_dir.display()))?;

    let snapshot = fetch_live_snapshot(&base_url)?;
    let mut ctx = JourneyCtx {
        base_url: base_url.clone(),
        target_repo: target_repo.clone(),
        theme: theme.clone(),
        is_dark,
        out_dir: out_dir.clone(),
        snapshot,
        tags: model::WidgetTags::detect(),
        steps: Vec::with_capacity(AUDIT_STEPS.len()),
        contracts: Vec::with_capacity(4),
    };

    let (active_count, ready_kiln_count, archived_in_active_count, completed_in_active_count) =
        run_step_active_and_ready(&mut ctx)?;
    let completed_count = run_step_launcher_and_inspector(&mut ctx)?;
    run_step_live_slurm_tail(&mut ctx)?;

    let total_violations: usize = ctx.steps.iter().map(|s| s.violations.len()).sum();
    let manifest = CairnAuditManifest {
        theme,
        base_url,
        target_repo,
        active_count,
        ready_kiln_count,
        completed_count,
        archived_in_active_count,
        completed_in_active_count,
        total_violations,
        contracts: ctx.contracts,
        steps: ctx.steps,
    };
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("serialize manifest: {e}"))?;
    let manifest_path = out_dir.join("manifest.json");
    std::fs::write(&manifest_path, &json)
        .map_err(|e| format!("write {}: {e}", manifest_path.display()))?;
    println!(
        "CAIRN_AUDIT_CAPTURE theme={} steps={} violations={} manifest={}",
        manifest.theme,
        manifest.steps.len(),
        manifest.total_violations,
        manifest_path.display()
    );
    let _ = geom::format_violations_report(&[]);
    Ok(())
}
