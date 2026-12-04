//! Full-component headless UI + live-contract audit framework covering every
//! view, drawer, form, modal, and live HTTP contract in `kiln-cockpit-gui`.
//!
//! Orchestrated by the modular Lattice workflows in `workflows/audit-*.ncl` and
//! `workflows/audit-all-cockpit-ui.ncl`.

mod chrome_logs_responsive;
mod cmd_machines;
mod editor_egglog;
mod forms_diffs_projects;
mod inbox_claims_mq;
mod kiln_web_surface;
mod machines_editor_deep;
mod stress_edge_interactions;
mod work_slurm_panes;

use super::super::engine::{self, model, verify};
use super::bitmap::RgbaCanvas;
use super::compare::{
    PixelDiffReport, compare_canvases, compose_contact_sheet, decode_uncompressed_png,
};
use super::deck;

const MIN_STATE_DIFF_PCT: f64 = 0.25;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct StepRecord {
    pub(super) step: String,
    pub(super) viewport: [u32; 2],
    pub(super) png_path: String,
    pub(super) blake3: String,
    pub(super) violations: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct ContractCheck {
    pub(super) name: String,
    pub(super) passed: bool,
    pub(super) detail: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct DomainAuditManifest {
    pub(super) domain: String,
    pub(super) theme: String,
    pub(super) base_url: String,
    pub(super) total_violations: usize,
    pub(super) contracts: Vec<ContractCheck>,
    pub(super) steps: Vec<StepRecord>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct DomainComparisonReport {
    pub(super) domain: String,
    pub(super) verdict: String,
    pub(super) failures: Vec<String>,
    pub(super) dark_violations: usize,
    pub(super) paper_violations: usize,
    pub(super) state_transitions: Vec<PixelDiffReport>,
    pub(super) contact_sheets: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
struct MasterAuditReport {
    verdict: String,
    domains_passed: usize,
    domains_total: usize,
    total_violations: usize,
    failures: Vec<String>,
    domains: Vec<MasterDomainEntry>,
}

#[derive(Debug, Clone, serde::Serialize)]
struct MasterDomainEntry {
    domain: String,
    verdict: String,
    violations: usize,
    failures: Vec<String>,
    contact_sheets: Vec<String>,
}

pub(super) struct DomainAuditCtx {
    pub(super) domain: String,
    pub(super) base_url: String,
    pub(super) theme: String,
    pub(super) is_dark: bool,
    pub(super) out_dir: std::path::PathBuf,
    pub(super) snapshot: crate::core::CockpitSnapshot,
    pub(super) dense_fallback: crate::core::CockpitSnapshot,
    tags: model::WidgetTags,
    pub(super) steps: Vec<StepRecord>,
    pub(super) contracts: Vec<ContractCheck>,
}

impl DomainAuditCtx {
    pub(super) fn from_env(domain: &str) -> Result<Self, String> {
        let base_url = std::env::var("KILN_UI_AUDIT_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:8095".to_owned());
        let theme = std::env::var("KILN_UI_AUDIT_THEME").unwrap_or_else(|_| "paper".to_owned());
        let is_dark = theme.eq_ignore_ascii_case("dark");
        let root = std::env::var("KILN_UI_AUDIT_DIR")
            .unwrap_or_else(|_| format!("/tmp/kiln-ui-full-audit/{domain}"));
        let out_dir = std::path::PathBuf::from(&root).join(&theme);
        std::fs::create_dir_all(&out_dir)
            .map_err(|e| format!("create_dir_all {}: {e}", out_dir.display()))?;
        let live_snap = iced::futures::executor::block_on(
            crate::client::fetch_snapshot_for_connection(
                &base_url,
                crate::core::HC_ALL_CONNECTION_ID,
            ),
        );
        let dense_fallback = super::super::seed::dense_cockpit_snapshot()?;
        let snapshot = if live_snap.error.is_none() && !live_snap.machines.is_empty() {
            live_snap
        } else {
            dense_fallback.clone()
        };
        Ok(Self {
            domain: domain.to_owned(),
            base_url,
            theme,
            is_dark,
            out_dir,
            snapshot,
            dense_fallback,
            tags: model::WidgetTags::detect(),
            steps: Vec::with_capacity(8),
            contracts: Vec::with_capacity(8),
        })
    }

    pub(super) fn make_app(&self, tab: crate::core::CockpitTab) -> crate::shell::CockpitApp {
        let mut modules = crate::core::CockpitModuleConfig::default();
        modules.enable(crate::core::CockpitTab::Egglog);
        let (mut app, _) = crate::shell::CockpitApp::new(self.base_url.clone(), modules, tab);
        app.loading = false;
        app.dark_mode = self.is_dark;
        app.snapshot = self.snapshot.clone();
        app.last_watch_rv = app.snapshot.head_rv;
        app.gauges.set_targets(&app.snapshot.machines);
        engine::dispatch(&mut app, crate::shell::Message::Noop);
        app
    }

    pub(super) fn capture_step(
        &mut self,
        step: &str,
        app: &crate::shell::CockpitApp,
        viewport: iced::Size,
        scroll_rel_y: f32,
    ) -> Result<(), String> {
        let label = format!("audit-{} step={step} theme={}", self.domain, self.theme);
        let found = verify::inspect_app_view(app, viewport, &self.tags, &label);
        let violations: Vec<String> = found
            .iter()
            .map(|v| format!("[{:?}] {}: {}", v.kind, v.context, v.detail))
            .collect();
        let path = self.out_dir.join(format!("{step}.png"));
        deck::render_app_to_png_scrolled(app, viewport, scroll_rel_y, &path)?;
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

    pub(super) fn record_contract(&mut self, name: &str, passed: bool, detail: String) {
        self.contracts.push(ContractCheck {
            name: name.to_owned(),
            passed,
            detail,
        });
    }

    pub(super) fn finish(self) -> Result<(), String> {
        let total_violations: usize = self.steps.iter().map(|s| s.violations.len()).sum();
        let manifest = DomainAuditManifest {
            domain: self.domain,
            theme: self.theme,
            base_url: self.base_url,
            total_violations,
            contracts: self.contracts,
            steps: self.steps,
        };
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("serialize manifest: {e}"))?;
        let manifest_path = self.out_dir.join("manifest.json");
        std::fs::write(&manifest_path, &json)
            .map_err(|e| format!("write {}: {e}", manifest_path.display()))?;
        println!(
            "UI_AUDIT_CAPTURE domain={} theme={} steps={} violations={} manifest={}",
            manifest.domain,
            manifest.theme,
            manifest.steps.len(),
            manifest.total_violations,
            manifest_path.display()
        );
        Ok(())
    }
}

pub(super) fn sync_pass_sentinel(
    root_dir: &std::path::Path,
    verdict: &str,
    summary: &str,
) -> Result<(), String> {
    let pass_sentinel = root_dir.join("PASS.ok");
    if verdict == "PASS" {
        std::fs::write(&pass_sentinel, format!("AUDIT_VERDICT=PASS\n{summary}\n"))
            .map_err(|e| format!("write {}: {e}", pass_sentinel.display()))
    } else {
        let _ = std::fs::remove_file(&pass_sentinel);
        Ok(())
    }
}

#[test]
fn pass_sentinel_created_on_pass_and_removed_on_fail() -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!(
        "kiln-cockpit-sentinel-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("create_dir_all: {e}"))?;
    sync_pass_sentinel(&tmp, "PASS", "domain=test")?;
    assert!(tmp.join("PASS.ok").exists(), "PASS must write PASS.ok");
    sync_pass_sentinel(&tmp, "FAIL", "domain=test")?;
    assert!(
        !tmp.join("PASS.ok").exists(),
        "FAIL must remove PASS.ok so Lattice file-read gate aborts"
    );
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

fn save_png(canvas: &RgbaCanvas, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    std::fs::write(path, canvas.encode_png()).map_err(|e| format!("write {}: {e}", path.display()))
}

fn load_manifest(path: &std::path::Path) -> Result<DomainAuditManifest, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
}

fn load_canvases(
    theme_dir: &std::path::Path,
    steps: &[&str],
) -> Result<Vec<(String, RgbaCanvas)>, String> {
    let mut out = Vec::with_capacity(steps.len());
    for step in steps {
        let path = theme_dir.join(format!("{step}.png"));
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let canvas = decode_uncompressed_png(&bytes)
            .map_err(|e| format!("decode {}: {e}", path.display()))?;
        out.push(((*step).to_owned(), canvas));
    }
    Ok(out)
}

pub(super) fn run_domain_compare(
    domain: &str,
    steps: &[&str],
    transitions: &[(&str, usize, usize)],
) -> Result<(), String> {
    let root_str = std::env::var("KILN_UI_AUDIT_DIR")
        .unwrap_or_else(|_| format!("/tmp/kiln-ui-full-audit/{domain}"));
    let root_dir = std::path::PathBuf::from(&root_str);
    let diff_dir = root_dir.join("diffs");
    std::fs::create_dir_all(&diff_dir)
        .map_err(|e| format!("create_dir_all {}: {e}", diff_dir.display()))?;

    let dark_m = load_manifest(&root_dir.join("dark/manifest.json"))?;
    let paper_m = load_manifest(&root_dir.join("paper/manifest.json"))?;
    let dark_c = load_canvases(&root_dir.join("dark"), steps)?;
    let paper_c = load_canvases(&root_dir.join("paper"), steps)?;

    let mut failures = Vec::new();
    for m in [&dark_m, &paper_m] {
        if m.total_violations > 0 {
            let sample: Vec<String> = m
                .steps
                .iter()
                .flat_map(|s| s.violations.iter().take(2).cloned())
                .take(4)
                .collect();
            failures.push(format!(
                "{} theme={} has {} violations: {}",
                m.domain,
                m.theme,
                m.total_violations,
                sample.join(" | ")
            ));
        }
        for c in &m.contracts {
            if !c.passed {
                failures.push(format!(
                    "{} theme={} contract `{}` FAILED: {}",
                    m.domain, m.theme, c.name, c.detail
                ));
            }
        }
    }

    let mut state_transitions = Vec::new();
    for (theme, canvases) in [("dark", &dark_c), ("paper", &paper_c)] {
        for &(name, ia, ib) in transitions {
            let (Some((_, ca)), Some((_, cb))) = (canvases.get(ia), canvases.get(ib)) else {
                continue;
            };
            let label = format!("{domain}_{theme}_{name}");
            let (rep, heatmap) = compare_canvases(ca, cb, &label)?;
            let strip = compose_contact_sheet(
                &[ca, cb, &heatmap],
                3,
                iced::Color::from_rgb8(18, 22, 28),
            );
            save_png(&strip, &diff_dir.join(format!("compare_{label}.png")))?;
            if rep.changed_pct < MIN_STATE_DIFF_PCT {
                failures.push(format!(
                    "transition `{label}` changed only {:.3}% pixels (expected >= {MIN_STATE_DIFF_PCT}%)",
                    rep.changed_pct
                ));
            }
            state_transitions.push(rep);
        }
    }

    let dark_refs: Vec<&RgbaCanvas> = dark_c.iter().map(|(_, c)| c).collect();
    let paper_refs: Vec<&RgbaCanvas> = paper_c.iter().map(|(_, c)| c).collect();
    let sheet_dark = root_dir.join("contact_sheet_dark.png");
    let sheet_paper = root_dir.join("contact_sheet_paper.png");
    save_png(
        &compose_contact_sheet(&dark_refs, 3, iced::Color::from_rgb8(14, 17, 22)),
        &sheet_dark,
    )?;
    save_png(
        &compose_contact_sheet(&paper_refs, 3, iced::Color::from_rgb8(232, 234, 236)),
        &sheet_paper,
    )?;

    let verdict = if failures.is_empty() { "PASS" } else { "FAIL" }.to_owned();
    let report = DomainComparisonReport {
        domain: domain.to_owned(),
        verdict,
        failures,
        dark_violations: dark_m.total_violations,
        paper_violations: paper_m.total_violations,
        state_transitions,
        contact_sheets: vec![
            sheet_dark.display().to_string(),
            sheet_paper.display().to_string(),
        ],
    };
    let pretty = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("serialize report: {e}"))?;
    std::fs::write(root_dir.join("comparison_report.json"), &pretty)
        .map_err(|e| format!("write comparison_report.json: {e}"))?;
    let pass_sentinel = root_dir.join("PASS.ok");
    if report.verdict == "PASS" {
        std::fs::write(&pass_sentinel, format!("AUDIT_VERDICT=PASS\ndomain={domain}\n"))
            .map_err(|e| format!("write {}: {e}", pass_sentinel.display()))?;
    } else {
        let _ = std::fs::remove_file(&pass_sentinel);
    }
    let compact = serde_json::to_string(&report)
        .map_err(|e| format!("serialize compact report: {e}"))?;
    println!("AUDIT_VERDICT={}", report.verdict);
    println!("{compact}");
    Ok(())
}

#[test]
#[ignore = "invoked by master Lattice workflow workflows/audit-all-cockpit-ui.ncl"]
fn audit_master_summary() -> Result<(), String> {
    let root_str = std::env::var("KILN_UI_MASTER_AUDIT_DIR")
        .unwrap_or_else(|_| "/tmp/kiln-ui-full-audit".to_owned());
    let root_dir = std::path::PathBuf::from(&root_str);
    let cairn_dir = std::env::var("KILN_CAIRN_AUDIT_DIR")
        .unwrap_or_else(|_| "/tmp/kiln-cairn-ui-audit".to_owned());
    let domain_paths: [(&str, std::path::PathBuf); 10] = [
        (
            "cmd-machines",
            root_dir.join("cmd-machines/comparison_report.json"),
        ),
        (
            "inbox-claims-mq",
            root_dir.join("inbox-claims-mq/comparison_report.json"),
        ),
        (
            "work-slurm-panes",
            root_dir.join("work-slurm-panes/comparison_report.json"),
        ),
        (
            "cairn",
            std::path::PathBuf::from(&cairn_dir).join("comparison_report.json"),
        ),
        (
            "editor-egglog",
            root_dir.join("editor-egglog/comparison_report.json"),
        ),
        (
            "chrome-logs-responsive",
            root_dir.join("chrome-logs-responsive/comparison_report.json"),
        ),
        (
            "forms-diffs-projects",
            root_dir.join("forms-diffs-projects/comparison_report.json"),
        ),
        (
            "machines-editor-deep",
            root_dir.join("machines-editor-deep/comparison_report.json"),
        ),
        (
            "kiln-web-surface",
            root_dir.join("kiln-web-surface/comparison_report.json"),
        ),
        (
            "stress-edge-interactions",
            root_dir.join("stress-edge-interactions/comparison_report.json"),
        ),
    ];

    let mut domains = Vec::with_capacity(domain_paths.len());
    let mut all_failures = Vec::new();
    let mut total_violations = 0usize;
    let mut domains_passed = 0usize;

    for (name, path) in &domain_paths {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("missing domain report {}: {e}", path.display()))?;
        let val: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| format!("parse {}: {e}", path.display()))?;
        let verdict = val
            .get("verdict")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("FAIL")
            .to_owned();
        let dark_v = val
            .get("dark_violations")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as usize;
        let paper_v = val
            .get("paper_violations")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as usize;
        let violations = dark_v.saturating_add(paper_v);
        total_violations = total_violations.saturating_add(violations);
        let failures: Vec<String> = val
            .get("failures")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let contact_sheets: Vec<String> = val
            .get("contact_sheets")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if verdict == "PASS" && failures.is_empty() {
            domains_passed = domains_passed.saturating_add(1);
        } else {
            for f in &failures {
                all_failures.push(format!("[{name}] {f}"));
            }
            if failures.is_empty() {
                all_failures.push(format!("[{name}] verdict={verdict}"));
            }
        }
        domains.push(MasterDomainEntry {
            domain: (*name).to_owned(),
            verdict,
            violations,
            failures,
            contact_sheets,
        });
    }

    let verdict = if all_failures.is_empty() && domains_passed == domain_paths.len() {
        "PASS"
    } else {
        "FAIL"
    }
    .to_owned();
    let master = MasterAuditReport {
        verdict,
        domains_passed,
        domains_total: domain_paths.len(),
        total_violations,
        failures: all_failures,
        domains,
    };
    let pretty = serde_json::to_string_pretty(&master)
        .map_err(|e| format!("serialize master report: {e}"))?;
    std::fs::write(root_dir.join("master_report.json"), &pretty)
        .map_err(|e| format!("write master_report.json: {e}"))?;
    let pass_sentinel = root_dir.join("PASS.ok");
    if master.verdict == "PASS" {
        std::fs::write(
            &pass_sentinel,
            format!(
                "AUDIT_VERDICT=PASS\ndomains_passed={}/{}\ntotal_violations={}\n",
                master.domains_passed, master.domains_total, master.total_violations
            ),
        )
        .map_err(|e| format!("write {}: {e}", pass_sentinel.display()))?;
    } else {
        let _ = std::fs::remove_file(&pass_sentinel);
    }
    let compact = serde_json::to_string(&master)
        .map_err(|e| format!("serialize compact master: {e}"))?;
    println!("AUDIT_VERDICT={}", master.verdict);
    println!("{compact}");
    Ok(())
}
