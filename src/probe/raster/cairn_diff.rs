//! Screenshot comparator, contact-sheet generator, and verdict gate for
//! `workflows/cairn-ui-headless-audit.ncl`.

use super::bitmap::RgbaCanvas;
use super::cairn_audit::{AUDIT_STEPS, CairnAuditManifest};
use super::compare::{
    PixelDiffReport, compare_canvases, compose_contact_sheet, decode_uncompressed_png,
};

const MIN_STATE_TRANSITION_DIFF_PCT: f64 = 0.5;

#[derive(Debug, Clone, serde::Serialize)]
struct ComparisonReport {
    verdict: String,
    failures: Vec<String>,
    dark_violations: usize,
    paper_violations: usize,
    state_transitions: Vec<PixelDiffReport>,
    baseline_diffs: Vec<PixelDiffReport>,
    contact_sheets: Vec<String>,
}

fn load_manifest(path: &std::path::Path) -> Result<CairnAuditManifest, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("read manifest {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse manifest {}: {e}", path.display()))
}

fn load_step_canvases(theme_dir: &std::path::Path) -> Result<Vec<(String, RgbaCanvas)>, String> {
    let mut out = Vec::with_capacity(AUDIT_STEPS.len());
    for step in AUDIT_STEPS {
        let path = theme_dir.join(format!("{step}.png"));
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let canvas = decode_uncompressed_png(&bytes)
            .map_err(|e| format!("decode {}: {e}", path.display()))?;
        out.push((step.to_owned(), canvas));
    }
    Ok(out)
}

fn save_png(canvas: &RgbaCanvas, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    std::fs::write(path, canvas.encode_png()).map_err(|e| format!("write {}: {e}", path.display()))
}

fn check_manifest_contracts(manifest: &CairnAuditManifest, failures: &mut Vec<String>) {
    if manifest.total_violations > 0 {
        failures.push(format!(
            "theme={} has {} layout/text invariant violations",
            manifest.theme, manifest.total_violations
        ));
    }
    if manifest.archived_in_active_count > 0 || manifest.completed_in_active_count > 0 {
        failures.push(format!(
            "theme={} ACTIVE board leaked archived={} completed={}",
            manifest.theme, manifest.archived_in_active_count, manifest.completed_in_active_count
        ));
    }
    for check in &manifest.contracts {
        if !check.passed {
            failures.push(format!(
                "theme={} contract `{}` FAILED: {}",
                manifest.theme, check.name, check.detail
            ));
        }
    }
}

fn compare_transitions(
    theme: &str,
    canvases: &[(String, RgbaCanvas)],
    diff_dir: &std::path::Path,
    reports: &mut Vec<PixelDiffReport>,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    let pairs: [(&str, usize, usize); 4] = [
        ("active_vs_ready_kiln", 0, 1),
        ("active_vs_launcher_agy", 0, 2),
        ("active_vs_inspector_agy", 0, 3),
        ("active_vs_completed", 0, 4),
    ];
    for (name, idx_a, idx_b) in pairs {
        let Some((_, ca)) = canvases.get(idx_a) else {
            continue;
        };
        let Some((_, cb)) = canvases.get(idx_b) else {
            continue;
        };
        let label = format!("{theme}_{name}");
        let (rep, heatmap) = compare_canvases(ca, cb, &label)?;
        let strip = compose_contact_sheet(
            &[ca, cb, &heatmap],
            3,
            iced::Color::from_rgb8(18, 22, 28),
        );
        save_png(&strip, &diff_dir.join(format!("compare_{label}.png")))?;
        if rep.changed_pct < MIN_STATE_TRANSITION_DIFF_PCT {
            failures.push(format!(
                "state transition `{label}` changed only {:.3}% pixels (expected >= {MIN_STATE_TRANSITION_DIFF_PCT}%)",
                rep.changed_pct
            ));
        }
        reports.push(rep);
    }
    Ok(())
}

fn compare_baseline(
    theme: &str,
    canvases: &[(String, RgbaCanvas)],
    baseline_root: &std::path::Path,
    diff_dir: &std::path::Path,
    baseline_diffs: &mut Vec<PixelDiffReport>,
) -> Result<(), String> {
    let base_theme_dir = baseline_root.join(theme);
    if !base_theme_dir.is_dir() {
        return Ok(());
    }
    for (step, current) in canvases {
        let base_path = base_theme_dir.join(format!("{step}.png"));
        let Ok(base_bytes) = std::fs::read(&base_path) else {
            continue;
        };
        let base_canvas = decode_uncompressed_png(&base_bytes)
            .map_err(|e| format!("decode baseline {}: {e}", base_path.display()))?;
        let label = format!("baseline_{theme}_{step}");
        let (rep, heatmap) = compare_canvases(&base_canvas, current, &label)?;
        if rep.changed_pixels > 0 {
            let strip = compose_contact_sheet(
                &[&base_canvas, current, &heatmap],
                3,
                iced::Color::from_rgb8(18, 22, 28),
            );
            save_png(&strip, &diff_dir.join(format!("regression_{theme}_{step}.png")))?;
        }
        baseline_diffs.push(rep);
    }
    Ok(())
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/cairn-ui-headless-audit.ncl"]
fn audit_cairn_compare_screenshots() -> Result<(), String> {
    let root_str = std::env::var("KILN_CAIRN_AUDIT_DIR")
        .unwrap_or_else(|_| "/tmp/kiln-cairn-ui-audit".to_owned());
    let root_dir = std::path::PathBuf::from(&root_str);
    let diff_dir = root_dir.join("diffs");
    std::fs::create_dir_all(&diff_dir)
        .map_err(|e| format!("create_dir_all {}: {e}", diff_dir.display()))?;

    let dark_manifest = load_manifest(&root_dir.join("dark/manifest.json"))?;
    let paper_manifest = load_manifest(&root_dir.join("paper/manifest.json"))?;
    let dark_canvases = load_step_canvases(&root_dir.join("dark"))?;
    let paper_canvases = load_step_canvases(&root_dir.join("paper"))?;

    let mut failures = Vec::new();
    check_manifest_contracts(&dark_manifest, &mut failures);
    check_manifest_contracts(&paper_manifest, &mut failures);

    let mut state_transitions = Vec::new();
    compare_transitions(
        "dark",
        &dark_canvases,
        &diff_dir,
        &mut state_transitions,
        &mut failures,
    )?;
    compare_transitions(
        "paper",
        &paper_canvases,
        &diff_dir,
        &mut state_transitions,
        &mut failures,
    )?;

    let mut baseline_diffs = Vec::new();
    if let Ok(base_str) = std::env::var("KILN_CAIRN_AUDIT_BASELINE_DIR")
        && !base_str.trim().is_empty()
    {
        let base_root = std::path::PathBuf::from(base_str.trim());
        compare_baseline("dark", &dark_canvases, &base_root, &diff_dir, &mut baseline_diffs)?;
        compare_baseline("paper", &paper_canvases, &base_root, &diff_dir, &mut baseline_diffs)?;
    }

    let dark_refs: Vec<&RgbaCanvas> = dark_canvases.iter().map(|(_, c)| c).collect();
    let paper_refs: Vec<&RgbaCanvas> = paper_canvases.iter().map(|(_, c)| c).collect();
    let sheet_dark_path = root_dir.join("contact_sheet_dark.png");
    let sheet_paper_path = root_dir.join("contact_sheet_paper.png");
    save_png(
        &compose_contact_sheet(&dark_refs, 3, iced::Color::from_rgb8(14, 17, 22)),
        &sheet_dark_path,
    )?;
    save_png(
        &compose_contact_sheet(&paper_refs, 3, iced::Color::from_rgb8(232, 234, 236)),
        &sheet_paper_path,
    )?;

    let verdict = if failures.is_empty() { "PASS" } else { "FAIL" }.to_owned();
    let report = ComparisonReport {
        verdict,
        failures,
        dark_violations: dark_manifest.total_violations,
        paper_violations: paper_manifest.total_violations,
        state_transitions,
        baseline_diffs,
        contact_sheets: vec![
            sheet_dark_path.display().to_string(),
            sheet_paper_path.display().to_string(),
        ],
    };
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("serialize comparison_report: {e}"))?;
    let report_path = root_dir.join("comparison_report.json");
    std::fs::write(&report_path, &json)
        .map_err(|e| format!("write {}: {e}", report_path.display()))?;
    let pass_sentinel = root_dir.join("PASS.ok");
    if report.verdict == "PASS" {
        std::fs::write(&pass_sentinel, "AUDIT_VERDICT=PASS\ndomain=cairn\n")
            .map_err(|e| format!("write {}: {e}", pass_sentinel.display()))?;
    } else {
        let _ = std::fs::remove_file(&pass_sentinel);
    }
    // Compact single-line JSON verdict for Lattice Condition gate matching `contains:AUDIT_VERDICT=PASS`.
    let compact = serde_json::to_string(&report)
        .map_err(|e| format!("serialize compact comparison_report: {e}"))?;
    println!("AUDIT_VERDICT={}", report.verdict);
    println!("{compact}");
    Ok(())
}
