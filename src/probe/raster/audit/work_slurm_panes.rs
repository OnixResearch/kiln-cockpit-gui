//! Domain 3 headless UI + live-contract audit:
//! `05 WORK QUEUE` (items, mine-only, admit drawer, PR approvals),
//! `05 WORK -> LIVE SLURM` (queue, submit drawer, live log tail on every job),
//! and `07 LIVE PANES` (`hc` connections, `+ CONNECT HC`, live pane capture).

use super::super::super::engine;
use super::{DomainAuditCtx, run_domain_compare};

const STEPS: [&str; 6] = [
    "01_work_items_board",
    "02_work_admit_drawer",
    "03_work_live_slurm_tail",
    "04_work_slurm_submit_drawer",
    "05_panes_live_overview",
    "06_panes_connect_hc_drawer",
];

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-work-slurm-panes.ncl"]
fn audit_work_slurm_panes_capture() -> Result<(), String> {
    let mut ctx = DomainAuditCtx::from_env("work-slurm-panes")?;
    let vp = iced::Size::new(1440.0, 960.0);

    // 1. 05 WORK QUEUE items + live scoped work probes
    let mut work_app = ctx.make_app(crate::core::CockpitTab::Work);
    let all_res = iced::futures::executor::block_on(crate::client::fetch_work_scoped(
        &ctx.base_url,
        false,
    ));
    let mine_res = iced::futures::executor::block_on(crate::client::fetch_work_scoped(
        &ctx.base_url,
        true,
    ));
    ctx.record_contract(
        "live_work_all_and_mine_ok",
        all_res.is_ok() && mine_res.is_ok(),
        format!("all_ok={} mine_ok={}", all_res.is_ok(), mine_res.is_ok()),
    );
    ctx.capture_step("01_work_items_board", &work_app, vp, 0.0)?;

    // 2. 05 WORK QUEUE admit drawer open
    engine::dispatch(&mut work_app, crate::shell::Message::ToggleWorkAdmitForm);
    ctx.capture_step("02_work_admit_drawer", &work_app, vp, 0.0)?;

    // 3. 05 WORK -> LIVE SLURM tail clicking EVERY live Slurm job
    let mut slurm_app = ctx.make_app(crate::core::CockpitTab::Work);
    engine::dispatch(
        &mut slurm_app,
        crate::shell::Message::SetWorkSubView(crate::core::WorkQueueSubView::LiveSlurm),
    );
    let live_job_ids: Vec<String> = slurm_app
        .snapshot
        .slurm_status
        .as_ref()
        .map(|s| s.jobs.iter().map(|j| j.external_ref.clone()).collect())
        .unwrap_or_default();

    let mut slurm_errors = Vec::new();
    for (idx, job_id) in live_job_ids.iter().enumerate() {
        let res = iced::futures::executor::block_on(crate::client::fetch_slurm_job_detail(
            &ctx.base_url,
            job_id,
        ));
        if let Err(err) = &res {
            slurm_errors.push(format!("{job_id}: {err}"));
        }
        if idx == 0 {
            engine::dispatch(
                &mut slurm_app,
                crate::shell::Message::SelectSlurmJob(job_id.clone()),
            );
            let ep_gen = slurm_app.endpoint_gen;
            engine::dispatch(
                &mut slurm_app,
                crate::shell::Message::SlurmJobDetailLoaded(ep_gen, job_id.clone(), res),
            );
        }
    }
    if live_job_ids.is_empty() {
        let synthetic_ok = crate::core::build_slurm_job_detail_subpath("slurm:13").is_ok();
        if !synthetic_ok {
            slurm_errors.push("synthetic slurm:13 rejected".to_owned());
        }
    }
    ctx.record_contract(
        "live_slurm_job_tail_all_jobs_ok",
        slurm_errors.is_empty(),
        format!(
            "live_jobs={} errors={}",
            live_job_ids.len(),
            slurm_errors.join("; ")
        ),
    );
    ctx.capture_step("03_work_live_slurm_tail", &slurm_app, vp, 0.0)?;

    // 4. 05 WORK -> LIVE SLURM submit drawer open
    engine::dispatch(
        &mut slurm_app,
        crate::shell::Message::ToggleSlurmWorkSubmitForm,
    );
    ctx.capture_step("04_work_slurm_submit_drawer", &slurm_app, vp, 0.0)?;

    // 5. 07 LIVE PANES + live hc connections & windows probe
    let mut panes_app = ctx.make_app(crate::core::CockpitTab::Panes);
    let mut etag_cache = crate::core::EtagCache::default();
    let hc_res = iced::futures::executor::block_on(crate::client::fetch_hc_connections(
        &ctx.base_url,
        &mut etag_cache,
    ));
    match &hc_res {
        Ok(crate::core::FetchOutcome::Modified(list)) => ctx.record_contract(
            "live_hc_connections_ok",
            !list.connections.is_empty(),
            format!("connections={}", list.connections.len()),
        ),
        Ok(crate::core::FetchOutcome::NotModified) => {
            ctx.record_contract("live_hc_connections_ok", true, "304 not modified".to_owned());
        }
        Err(err) => ctx.record_contract("live_hc_connections_ok", false, err.clone()),
    }
    let win_res = iced::futures::executor::block_on(crate::client::fetch_windows_for_connection(
        &ctx.base_url,
        crate::core::HC_ALL_CONNECTION_ID,
        &mut etag_cache,
    ));
    match &win_res {
        Ok(crate::core::FetchOutcome::Modified((panes, _raw))) => {
            let mut cap_detail = format!("panes={}", panes.len());
            let mut cap_ok = true;
            if let Some(first_pane) = panes.first() {
                match iced::futures::executor::block_on(crate::client::capture_pane(
                    &ctx.base_url,
                    &first_pane.machine,
                    &first_pane.pane_id,
                    crate::core::HC_ALL_CONNECTION_ID,
                )) {
                    Ok(cap) => {
                        cap_detail.push_str(&format!(
                            " captured={}:{} ({}B)",
                            first_pane.machine,
                            first_pane.pane_id,
                            cap.text.len()
                        ));
                    }
                    Err(err) => {
                        cap_ok = false;
                        cap_detail.push_str(&format!(" capture_err={err}"));
                    }
                }
            }
            ctx.record_contract("live_windows_and_pane_capture_ok", cap_ok, cap_detail);
        }
        Ok(crate::core::FetchOutcome::NotModified) => {
            ctx.record_contract(
                "live_windows_and_pane_capture_ok",
                true,
                "304 not modified".to_owned(),
            );
        }
        Err(err) => ctx.record_contract("live_windows_and_pane_capture_ok", false, err.clone()),
    }
    ctx.capture_step("05_panes_live_overview", &panes_app, vp, 0.0)?;

    // 6. 07 LIVE PANES + CONNECT HC drawer
    panes_app.hc_show_register_form = true;
    ctx.capture_step("06_panes_connect_hc_drawer", &panes_app, vp, 0.0)?;

    ctx.finish()
}

#[test]
#[ignore = "invoked by Lattice workflow workflows/audit-work-slurm-panes.ncl"]
fn audit_work_slurm_panes_compare() -> Result<(), String> {
    let transitions: [(&str, usize, usize); 4] = [
        ("work_vs_admit_drawer", 0, 1),
        ("work_vs_live_slurm", 0, 2),
        ("slurm_vs_submit_drawer", 2, 3),
        ("panes_vs_connect_hc", 4, 5),
    ];
    run_domain_compare("work-slurm-panes", &STEPS, &transitions)
}
