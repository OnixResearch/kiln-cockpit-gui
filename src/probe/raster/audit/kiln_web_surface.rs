//! Domain 9 live HTTP/HTML/JSON surface audit for `kiln-web-service` at
//! `https://kiln.blr.dev`: Cockpit WASM shell, SSR fallback, legacy console views,
//! proxied fleet APIs, and `POST /api/verify/egglog` (positive + CSRF Origin negative).

use super::{ContractCheck, DomainComparisonReport, sync_pass_sentinel};

fn call_ureq(res: Result<ureq::Response, ureq::Error>) -> Result<(u16, String, String), String> {
    match res {
        Ok(resp) => {
            let status = resp.status();
            let loc = resp.header("location").unwrap_or("").to_owned();
            let body = resp.into_string().unwrap_or_default();
            Ok((status, loc, body))
        }
        Err(ureq::Error::Status(code, resp)) => {
            let loc = resp.header("location").unwrap_or("").to_owned();
            let body = resp.into_string().unwrap_or_default();
            Ok((code, loc, body))
        }
        Err(ureq::Error::Transport(err)) => Err(format!("transport error: {err}")),
    }
}

fn probe_status_and_body(
    agent: &ureq::Agent,
    url: &str,
    expected_status: u16,
    must_contain: &[&str],
) -> (bool, String) {
    match call_ureq(agent.get(url).call()) {
        Ok((status, _, body)) => {
            let missing: Vec<&str> = must_contain
                .iter()
                .copied()
                .filter(|needle| !body.contains(needle))
                .collect();
            let ok = status == expected_status && missing.is_empty();
            (
                ok,
                format!(
                    "url={url} status={status} (expected {expected_status}) bytes={} missing={missing:?}",
                    body.len()
                ),
            )
        }
        Err(err) => (false, format!("url={url} {err}")),
    }
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-kiln-web-surface.ncl"]
fn audit_kiln_web_surface_probe() -> Result<(), String> {
    let remote = std::env::var("KILN_UI_REMOTE_URL")
        .unwrap_or_else(|_| crate::core::DEFAULT_REMOTE_URL.to_owned());
    let base = remote.trim_end_matches('/');
    let root_str = std::env::var("KILN_UI_AUDIT_DIR")
        .unwrap_or_else(|_| "/tmp/kiln-ui-full-audit/kiln-web-surface".to_owned());
    let root_dir = std::path::PathBuf::from(&root_str);
    std::fs::create_dir_all(&root_dir)
        .map_err(|e| format!("create_dir_all {}: {e}", root_dir.display()))?;

    let no_redirect = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(15))
        .build();
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(15))
        .build();

    let mut contracts: Vec<ContractCheck> = Vec::with_capacity(13);

    // 1. Root `/` redirects cleanly to `/cockpit/`
    match call_ureq(no_redirect.get(&format!("{base}/")).call()) {
        Ok((status, loc, _)) => {
            let ok = (status == 302 || status == 301 || status == 200)
                && (status == 200 || loc.contains("/cockpit"));
            contracts.push(ContractCheck {
                name: "web_root_redirects_to_cockpit".to_owned(),
                passed: ok,
                detail: format!("status={status} location='{loc}'"),
            });
        }
        Err(err) => contracts.push(ContractCheck {
            name: "web_root_redirects_to_cockpit".to_owned(),
            passed: false,
            detail: err,
        }),
    }

    // 2. `/cockpit/` WASM shell + `/cockpit/ssr` + legacy console pages
    for (name, path, needles) in [
        ("web_cockpit_wasm_shell", "/cockpit/", vec!["<html", "wasm"]),
        ("web_cockpit_ssr_html", "/cockpit/ssr", vec!["<html"]),
        ("web_legacy_runs_page", "/?page=runs", vec!["<html"]),
        ("web_legacy_work_page", "/?page=work", vec!["<html"]),
        ("web_legacy_reviews_page", "/?page=reviews", vec!["<html"]),
    ] {
        let (passed, detail) =
            probe_status_and_body(&agent, &format!("{base}{path}"), 200, &needles);
        contracts.push(ContractCheck {
            name: name.to_owned(),
            passed,
            detail,
        });
    }

    // 3. Proxied fleet JSON endpoints
    for (name, path) in [
        ("web_proxy_fleet_health", "/api/fleet/health"),
        ("web_proxy_fleet_machines", "/api/fleet/machines"),
        ("web_proxy_fleet_claims", "/api/fleet/claims"),
        ("web_proxy_fleet_projects", "/api/fleet/projects"),
        ("web_proxy_fleet_cairn_changes", "/api/fleet/cairn/changes"),
    ] {
        let url = format!("{base}{path}");
        match call_ureq(agent.get(&url).call()) {
            Ok((status, _, body)) => {
                let json_ok = serde_json::from_str::<serde_json::Value>(&body).is_ok();
                contracts.push(ContractCheck {
                    name: name.to_owned(),
                    passed: status == 200 && json_ok,
                    detail: format!("status={status} json_ok={json_ok} bytes={}", body.len()),
                });
            }
            Err(err) => contracts.push(ContractCheck {
                name: name.to_owned(),
                passed: false,
                detail: err,
            }),
        }
    }

    // 4. Negative CSRF invariant: POST /api/verify/egglog without Origin MUST be rejected
    let egglog_url = format!("{base}/api/verify/egglog");
    match call_ureq(
        agent
            .post(&egglog_url)
            .set("Content-Type", "application/json")
            .send_string(crate::core::SAMPLE_EGGLOG_WORKFLOW),
    ) {
        Ok((status, _, body)) => {
            let rejected = status == 403 || body.contains("origin_required");
            contracts.push(ContractCheck {
                name: "web_egglog_csrf_rejects_missing_origin".to_owned(),
                passed: rejected,
                detail: format!(
                    "status={status} body_snippet={}",
                    body.chars().take(120).collect::<String>()
                ),
            });
        }
        Err(err) => contracts.push(ContractCheck {
            name: "web_egglog_csrf_rejects_missing_origin".to_owned(),
            passed: false,
            detail: err,
        }),
    }

    // 5. Positive remote Egglog proof with valid Origin header
    match call_ureq(
        agent
            .post(&egglog_url)
            .set("Content-Type", "application/json")
            .set("Origin", base)
            .send_string(crate::core::SAMPLE_EGGLOG_WORKFLOW),
    ) {
        Ok((status, _, body)) => {
            let ok = status == 200 && (body.contains("equivalent") || body.contains("verified"));
            contracts.push(ContractCheck {
                name: "web_egglog_remote_proof_ok".to_owned(),
                passed: ok,
                detail: format!("status={status} bytes={}", body.len()),
            });
        }
        Err(err) => contracts.push(ContractCheck {
            name: "web_egglog_remote_proof_ok".to_owned(),
            passed: false,
            detail: err,
        }),
    }

    let failures: Vec<String> = contracts
        .iter()
        .filter(|c| !c.passed)
        .map(|c| format!("kiln-web-surface contract `{}` FAILED: {}", c.name, c.detail))
        .collect();
    let verdict = if failures.is_empty() { "PASS" } else { "FAIL" }.to_owned();
    let report = DomainComparisonReport {
        domain: "kiln-web-surface".to_owned(),
        verdict: verdict.clone(),
        failures,
        dark_violations: 0,
        paper_violations: 0,
        state_transitions: Vec::new(),
        contact_sheets: Vec::new(),
    };
    let pretty = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("serialize kiln-web-surface report: {e}"))?;
    std::fs::write(root_dir.join("comparison_report.json"), &pretty)
        .map_err(|e| format!("write comparison_report.json: {e}"))?;
    let contracts_json = serde_json::to_string_pretty(&contracts)
        .map_err(|e| format!("serialize contracts: {e}"))?;
    std::fs::write(root_dir.join("contracts.json"), &contracts_json)
        .map_err(|e| format!("write contracts.json: {e}"))?;
    sync_pass_sentinel(&root_dir, &verdict, "domain=kiln-web-surface")?;
    let compact = serde_json::to_string(&report)
        .map_err(|e| format!("serialize compact report: {e}"))?;
    println!("AUDIT_VERDICT={verdict}");
    println!("{compact}");
    Ok(())
}

#[test]
fn web_shell_enforces_mobile_webgl2_and_fatal_recovery_invariants() {
    let html = include_str!("../../../../web/index.html");
    for required in [
        "viewport-fit=cover",
        "100dvh",
        "touch-action: none",
        "hideNavigatorGpu",
        "hasWebGl2",
        "__kilnShowFatal",
        "webglcontextlost",
        "unhandledrejection",
        "/cockpit/ssr",
    ] {
        assert!(
            html.contains(required),
            "web/index.html missing required mobile anti-black-screen guard: `{required}`"
        );
    }
    // Must never blindly hide the loading overlay when winit throws its control-flow sentinel.
    if let Some(idx) = html.find("Using exceptions for control flow") {
        let after = html.get(idx..html.len().min(idx + 300)).unwrap_or("");
        assert!(
            !after.contains("hideOverlay()"),
            "web/index.html must not hide #cockpit-loading on winit control-flow exception before <canvas> mounts"
        );
    }
}

#[test]
fn mobile_390x844_compact_rail_renders_command_deck_and_cairn_without_blank_canvas()
-> Result<(), String> {
    let dense = super::super::super::seed::dense_cockpit_snapshot()?;
    let vp = iced::Size::new(390.0, 844.0);
    for tab in [crate::core::CockpitTab::Factory, crate::core::CockpitTab::Cairn] {
        let modules = crate::core::CockpitModuleConfig::default();
        let (mut app, _) =
            crate::shell::CockpitApp::new("http://127.0.0.1:8095".to_owned(), modules, tab);
        app.loading = false;
        app.dark_mode = true;
        app.hud.rail_compact = true;
        app.snapshot = dense.clone();
        super::super::super::engine::dispatch(&mut app, crate::shell::Message::Noop);
        let out = std::env::temp_dir().join(format!("kiln_mobile_390_{}.png", tab.as_str()));
        super::super::deck::render_app_to_png(&app, vp, &out)?;
        let bytes = std::fs::read(&out).map_err(|e| format!("read {}: {e}", out.display()))?;
        let img = super::super::compare::decode_uncompressed_png(&bytes)?;
        let _ = std::fs::remove_file(&out);
        let non_black = img
            .pixels
            .chunks_exact(4)
            .filter(|px| {
                matches!(px, [r, g, b, _] if *r > 24 || *g > 24 || *b > 24)
            })
            .count();
        assert!(
            non_black > 2_000,
            "mobile 390x844 {} rendered near-blank screen ({non_black} non-dark pixels)",
            tab.as_str()
        );
    }
    Ok(())
}
